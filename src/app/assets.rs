//! Embedded assets: Inter and JetBrains Mono (SIL OFL) and Lucide icons (ISC).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use egui::{Color32, FontData, FontDefinitions, FontFamily, Painter, Rect, Vec2};

use crate::fonts::{INTER, INTER_MEDIUM, INTER_SEMIBOLD, MONO};

const ICONS: &[(&str, &[u8])] = &[
    ("align-center", include_bytes!("../../assets/icons/align-center.svg")),
    ("align-center-horizontal", include_bytes!("../../assets/icons/align-center-horizontal.svg")),
    ("align-center-vertical", include_bytes!("../../assets/icons/align-center-vertical.svg")),
    ("align-end-horizontal", include_bytes!("../../assets/icons/align-end-horizontal.svg")),
    ("align-end-vertical", include_bytes!("../../assets/icons/align-end-vertical.svg")),
    ("align-horizontal-distribute-center", include_bytes!("../../assets/icons/align-horizontal-distribute-center.svg")),
    ("align-left", include_bytes!("../../assets/icons/align-left.svg")),
    ("align-right", include_bytes!("../../assets/icons/align-right.svg")),
    ("align-start-horizontal", include_bytes!("../../assets/icons/align-start-horizontal.svg")),
    ("align-start-vertical", include_bytes!("../../assets/icons/align-start-vertical.svg")),
    ("align-vertical-distribute-center", include_bytes!("../../assets/icons/align-vertical-distribute-center.svg")),
    ("arrow-down", include_bytes!("../../assets/icons/arrow-down.svg")),
    ("arrow-up", include_bytes!("../../assets/icons/arrow-up.svg")),
    ("blend", include_bytes!("../../assets/icons/blend.svg")),
    ("bold", include_bytes!("../../assets/icons/bold.svg")),
    ("bookmark", include_bytes!("../../assets/icons/bookmark.svg")),
    ("bring-to-front", include_bytes!("../../assets/icons/bring-to-front.svg")),
    ("check", include_bytes!("../../assets/icons/check.svg")),
    ("chevron-down", include_bytes!("../../assets/icons/chevron-down.svg")),
    ("chevron-left", include_bytes!("../../assets/icons/chevron-left.svg")),
    ("chevron-right", include_bytes!("../../assets/icons/chevron-right.svg")),
    ("chevron-up", include_bytes!("../../assets/icons/chevron-up.svg")),
    ("circle", include_bytes!("../../assets/icons/circle.svg")),
    ("circle-check", include_bytes!("../../assets/icons/circle-check.svg")),
    ("circle-help", include_bytes!("../../assets/icons/circle-help.svg")),
    ("clipboard-paste", include_bytes!("../../assets/icons/clipboard-paste.svg")),
    ("copy", include_bytes!("../../assets/icons/copy.svg")),
    ("copy-minus", include_bytes!("../../assets/icons/copy-minus.svg")),
    ("copy-x", include_bytes!("../../assets/icons/copy-x.svg")),
    ("crop", include_bytes!("../../assets/icons/crop.svg")),
    ("download", include_bytes!("../../assets/icons/download.svg")),
    ("eraser", include_bytes!("../../assets/icons/eraser.svg")),
    ("eye", include_bytes!("../../assets/icons/eye.svg")),
    ("eye-off", include_bytes!("../../assets/icons/eye-off.svg")),
    ("file-down", include_bytes!("../../assets/icons/file-down.svg")),
    ("file-output", include_bytes!("../../assets/icons/file-output.svg")),
    ("file-plus", include_bytes!("../../assets/icons/file-plus.svg")),
    ("file-up", include_bytes!("../../assets/icons/file-up.svg")),
    ("flip-horizontal-2", include_bytes!("../../assets/icons/flip-horizontal-2.svg")),
    ("flip-vertical-2", include_bytes!("../../assets/icons/flip-vertical-2.svg")),
    ("folder-open", include_bytes!("../../assets/icons/folder-open.svg")),
    ("gauge", include_bytes!("../../assets/icons/gauge.svg")),
    ("grid-3x3", include_bytes!("../../assets/icons/grid-3x3.svg")),
    ("group", include_bytes!("../../assets/icons/group.svg")),
    ("heart", include_bytes!("../../assets/icons/heart.svg")),
    ("hexagon", include_bytes!("../../assets/icons/hexagon.svg")),
    ("house", include_bytes!("../../assets/icons/house.svg")),
    ("image", include_bytes!("../../assets/icons/image.svg")),
    ("image-plus", include_bytes!("../../assets/icons/image-plus.svg")),
    ("info", include_bytes!("../../assets/icons/info.svg")),
    ("italic", include_bytes!("../../assets/icons/italic.svg")),
    ("keyboard", include_bytes!("../../assets/icons/keyboard.svg")),
    ("layers", include_bytes!("../../assets/icons/layers.svg")),
    ("layout-dashboard", include_bytes!("../../assets/icons/layout-dashboard.svg")),
    ("layout-grid", include_bytes!("../../assets/icons/layout-grid.svg")),
    ("link", include_bytes!("../../assets/icons/link.svg")),
    ("link-2", include_bytes!("../../assets/icons/link-2.svg")),
    ("list", include_bytes!("../../assets/icons/list.svg")),
    ("lock", include_bytes!("../../assets/icons/lock.svg")),
    ("lock-open", include_bytes!("../../assets/icons/lock-open.svg")),
    ("magnet", include_bytes!("../../assets/icons/magnet.svg")),
    ("maximize", include_bytes!("../../assets/icons/maximize.svg")),
    ("merge", include_bytes!("../../assets/icons/merge.svg")),
    ("minus", include_bytes!("../../assets/icons/minus.svg")),
    ("mouse-pointer-2", include_bytes!("../../assets/icons/mouse-pointer-2.svg")),
    ("octagon", include_bytes!("../../assets/icons/octagon.svg")),
    ("package", include_bytes!("../../assets/icons/package.svg")),
    ("pen-tool", include_bytes!("../../assets/icons/pen-tool.svg")),
    ("pencil", include_bytes!("../../assets/icons/pencil.svg")),
    ("pentagon", include_bytes!("../../assets/icons/pentagon.svg")),
    ("plus", include_bytes!("../../assets/icons/plus.svg")),
    ("printer", include_bytes!("../../assets/icons/printer.svg")),
    ("puzzle", include_bytes!("../../assets/icons/puzzle.svg")),
    ("redo-2", include_bytes!("../../assets/icons/redo-2.svg")),
    ("replace", include_bytes!("../../assets/icons/replace.svg")),
    ("rotate-cw", include_bytes!("../../assets/icons/rotate-cw.svg")),
    ("route", include_bytes!("../../assets/icons/route.svg")),
    ("ruler", include_bytes!("../../assets/icons/ruler.svg")),
    ("save", include_bytes!("../../assets/icons/save.svg")),
    ("scan", include_bytes!("../../assets/icons/scan.svg")),
    ("scissors", include_bytes!("../../assets/icons/scissors.svg")),
    ("search", include_bytes!("../../assets/icons/search.svg")),
    ("send-to-back", include_bytes!("../../assets/icons/send-to-back.svg")),
    ("settings", include_bytes!("../../assets/icons/settings.svg")),
    ("shapes", include_bytes!("../../assets/icons/shapes.svg")),
    ("signature", include_bytes!("../../assets/icons/signature.svg")),
    ("slash", include_bytes!("../../assets/icons/slash.svg")),
    ("slice", include_bytes!("../../assets/icons/slice.svg")),
    ("snowflake", include_bytes!("../../assets/icons/snowflake.svg")),
    ("spline", include_bytes!("../../assets/icons/spline.svg")),
    ("spline-pointer", include_bytes!("../../assets/icons/spline-pointer.svg")),
    ("split", include_bytes!("../../assets/icons/split.svg")),
    ("spray-can", include_bytes!("../../assets/icons/spray-can.svg")),
    ("square", include_bytes!("../../assets/icons/square.svg")),
    ("square-round-corner", include_bytes!("../../assets/icons/square-round-corner.svg")),
    ("square-square", include_bytes!("../../assets/icons/square-square.svg")),
    ("stamp", include_bytes!("../../assets/icons/stamp.svg")),
    ("star", include_bytes!("../../assets/icons/star.svg")),
    ("trash-2", include_bytes!("../../assets/icons/trash-2.svg")),
    ("triangle", include_bytes!("../../assets/icons/triangle.svg")),
    ("triangle-alert", include_bytes!("../../assets/icons/triangle-alert.svg")),
    ("type", include_bytes!("../../assets/icons/type.svg")),
    ("undo-2", include_bytes!("../../assets/icons/undo-2.svg")),
    ("ungroup", include_bytes!("../../assets/icons/ungroup.svg")),
    ("unlink", include_bytes!("../../assets/icons/unlink.svg")),
    ("unlink-2", include_bytes!("../../assets/icons/unlink-2.svg")),
    ("wifi-off", include_bytes!("../../assets/icons/wifi-off.svg")),
    ("x", include_bytes!("../../assets/icons/x.svg")),
    ("zoom-in", include_bytes!("../../assets/icons/zoom-in.svg")),
    ("zoom-out", include_bytes!("../../assets/icons/zoom-out.svg")),
];

/// Inter for the UI (with egui's faces behind it for symbols), JetBrains Mono for numbers.
pub fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    for (name, bytes) in [("Inter", INTER), ("Inter-Medium", INTER_MEDIUM), ("Inter-SemiBold", INTER_SEMIBOLD), ("JetBrainsMono", MONO)] {
        defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    defs.families.entry(FontFamily::Proportional).or_default().insert(0, "Inter".into());
    defs.families.entry(FontFamily::Monospace).or_default().insert(0, "JetBrainsMono".into());
    for (family, face) in [(craft_ui::fonts::MEDIUM, "Inter-Medium"), (craft_ui::fonts::SEMIBOLD, "Inter-SemiBold")] {
        let stack = defs.families.entry(FontFamily::Name(family.into())).or_default();
        stack.push(face.into());
        stack.extend(fallback.iter().cloned());
    }
    defs
}

/// The icons recoloured white so egui can tint them, with a slightly lighter stroke.
fn white_icons() -> &'static HashMap<&'static str, Arc<[u8]>> {
    static MAP: OnceLock<HashMap<&'static str, Arc<[u8]>>> = OnceLock::new();
    MAP.get_or_init(|| {
        ICONS
            .iter()
            .map(|(name, bytes)| {
                let svg = String::from_utf8_lossy(bytes).replace("currentColor", "#ffffff").replace("stroke-width=\"2\"", "stroke-width=\"1.75\"");
                (*name, Arc::from(svg.into_bytes().into_boxed_slice()))
            })
            .collect()
    })
}

const APP_ICON: &[u8] = include_bytes!("../../assets/icon-128.png");

/// The window icon (packaging/icons/magiccraft.svg at 128 px).
pub fn app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(APP_ICON, image::ImageFormat::Png).ok()?.into_rgba8();
    Some(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

#[cfg(test)]
pub fn has_icon(name: &str) -> bool {
    white_icons().contains_key(name)
}

pub fn icon_image(name: &str, size: f32, tint: Color32) -> Option<egui::Image<'static>> {
    let bytes = white_icons().get(name)?.clone();
    Some(
        egui::Image::from_bytes(format!("bytes://icons/{name}.svg"), egui::load::Bytes::Shared(bytes))
            .fit_to_exact_size(Vec2::splat(size))
            .tint(tint),
    )
}

/// craft-ui's icon painter.
pub fn paint_icon(painter: &Painter, rect: Rect, name: &str, color: Color32) -> bool {
    let size = rect.width().min(rect.height()).round().max(1.0);
    let Some(img) = icon_image(name, size, color) else { return false };
    match img.load_for_size(painter.ctx(), Vec2::splat(size)) {
        Ok(egui::load::TexturePoll::Ready { texture }) => {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture.id, Rect::from_center_size(rect.center(), Vec2::splat(size)), uv, color);
            true
        }
        // Rasterising: it appears on the next frame.
        Ok(egui::load::TexturePoll::Pending { .. }) => true,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_the_app_uses_is_embedded() {
        for name in super::super::commands::ICONS_USED {
            assert!(has_icon(name), "missing icon {name}");
        }
    }

    #[test]
    fn app_icon_decodes() {
        let icon = app_icon().expect("icon");
        assert_eq!((icon.width, icon.height), (128, 128));
        assert_eq!(icon.rgba.len(), 128 * 128 * 4);
    }

    #[test]
    fn fonts_define_the_craft_weights() {
        let defs = fonts();
        for f in [craft_ui::fonts::MEDIUM, craft_ui::fonts::SEMIBOLD] {
            assert!(defs.families.get(&FontFamily::Name(f.into())).is_some_and(|s| !s.is_empty()));
        }
    }
}
