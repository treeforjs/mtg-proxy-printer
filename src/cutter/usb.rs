//! USB transport through nusb (pure Rust, no libusb needed).

use std::time::Duration;

use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, In, Out, TransferError};

use super::gpgl::{self, CutterModel};
use super::{CutterError, Transport};

const EP_OUT: u8 = 0x01;
const EP_IN: u8 = 0x82;
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// A cutter seen on the bus.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundCutter {
    pub model: CutterModel,
    pub bus: String,
    pub address: u8,
    pub serial: Option<String>,
}

impl FoundCutter {
    pub fn label(&self) -> String {
        format!("{} (USB bus {} device {})", self.model.name, self.bus, self.address)
    }
}

fn usb_error(e: nusb::Error, what: &str) -> CutterError {
    match e.kind() {
        nusb::ErrorKind::PermissionDenied => CutterError::PermissionDenied(format!("{what}: {e}")),
        nusb::ErrorKind::Busy => CutterError::Busy(format!("{what}: {e}")),
        nusb::ErrorKind::NotFound | nusb::ErrorKind::Disconnected => CutterError::NotFound,
        _ => CutterError::Io(format!("{what}: {e}")),
    }
}

fn transfer_error(e: TransferError, what: &'static str) -> CutterError {
    match e {
        TransferError::Cancelled => CutterError::Timeout(what),
        TransferError::Disconnected => CutterError::Io("the cutter was unplugged".into()),
        e => CutterError::Io(format!("{what}: {e}")),
    }
}

/// Every supported cutter that's plugged in.
pub fn find_cutters() -> Result<Vec<FoundCutter>, CutterError> {
    let devices = nusb::list_devices().wait().map_err(|e| CutterError::Usb(e.to_string()))?;
    Ok(devices
        .filter(|d| d.vendor_id() == gpgl::GRAPHTEC_VENDOR_ID)
        .filter_map(|d| {
            Some(FoundCutter {
                model: gpgl::model_for_product(d.product_id())?,
                bus: d.bus_id().to_owned(),
                address: d.device_address(),
                serial: d.serial_number().map(str::to_owned),
            })
        })
        .collect())
}

pub struct UsbTransport {
    found: FoundCutter,
    out_ep: nusb::Endpoint<Bulk, Out>,
    in_ep: nusb::Endpoint<Bulk, In>,
    _interface: nusb::Interface,
}

impl UsbTransport {
    /// Open the first supported cutter.
    pub fn open_first() -> Result<Self, CutterError> {
        let devices = nusb::list_devices().wait().map_err(|e| CutterError::Usb(e.to_string()))?;
        for info in devices {
            if info.vendor_id() != gpgl::GRAPHTEC_VENDOR_ID {
                continue;
            }
            let Some(model) = gpgl::model_for_product(info.product_id()) else { continue };
            let found =
                FoundCutter { model, bus: info.bus_id().to_owned(), address: info.device_address(), serial: info.serial_number().map(str::to_owned) };
            let device = info.open().wait().map_err(|e| usb_error(e, "opening the device"))?;
            // The kernel's usblp printer driver often grabs the cutter first.
            let interface = device.detach_and_claim_interface(0).wait().map_err(|e| usb_error(e, "claiming the interface"))?;
            let out_ep = interface.endpoint::<Bulk, Out>(EP_OUT).map_err(|e| usb_error(e, "opening the output endpoint"))?;
            let in_ep = interface.endpoint::<Bulk, In>(EP_IN).map_err(|e| usb_error(e, "opening the input endpoint"))?;
            return Ok(Self { found, out_ep, in_ep, _interface: interface });
        }
        Err(CutterError::NotFound)
    }
}

impl Transport for UsbTransport {
    fn write(&mut self, data: &[u8]) -> Result<(), CutterError> {
        let mut buf = Buffer::new(data.len());
        buf.extend_from_slice(data);
        let done = self.out_ep.transfer_blocking(buf, WRITE_TIMEOUT);
        done.status.map_err(|e| transfer_error(e, "taking the commands"))?;
        if done.actual_len < data.len() {
            return Err(CutterError::Io(format!("only {} of {} bytes were sent", done.actual_len, data.len())));
        }
        Ok(())
    }

    fn read(&mut self, timeout: Duration) -> Result<Vec<u8>, CutterError> {
        let packet = self.in_ep.max_packet_size().max(1);
        let done = self.in_ep.transfer_blocking(Buffer::new(packet), timeout);
        match done.status {
            Ok(()) => Ok(done.buffer.into_vec()),
            Err(TransferError::Cancelled) => Ok(Vec::new()), // nothing arrived in time
            Err(e) => Err(transfer_error(e, "answering")),
        }
    }

    fn model(&self) -> CutterModel {
        self.found.model
    }

    fn description(&self) -> String {
        self.found.label()
    }
}
