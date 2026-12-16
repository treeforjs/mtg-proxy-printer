//! Every command the app can run, with its label, shortcut and icon, for the palette, the
//! keyboard and the buttons alike.

use egui::{Key, KeyboardShortcut, Modifiers};

/// The three steps of the job, shown as tabs in the top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Cards,
    Print,
    Cut,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Cards, Mode::Print, Mode::Cut];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Cards => "Cards",
            Mode::Print => "Print",
            Mode::Cut => "Cut",
        }
    }

    /// The label a design's first step has: it's where the design is made.
    pub fn label_for(self, design: bool) -> &'static str {
        match self {
            Mode::Cards if design => "Design",
            m => m.label(),
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Mode::Cards => "mode.cards",
            Mode::Print => "mode.print",
            Mode::Cut => "mode.cut",
        }
    }
}

pub struct Command {
    pub id: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    pub keywords: &'static str,
    pub icon: Option<&'static str>,
    pub shortcut: Option<KeyboardShortcut>,
    /// Other keys that run it too, such as Ctrl+Tab beside Ctrl+Page Down.
    pub also: &'static [KeyboardShortcut],
}

const fn cmd(id: &'static str, label: &'static str, detail: &'static str, icon: Option<&'static str>) -> Command {
    Command { id, label, detail, keywords: "", icon, shortcut: None, also: &[] }
}

const CMD_SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: true };
const CMD_ALT: Modifiers = Modifiers { alt: true, ctrl: false, shift: false, mac_cmd: false, command: true };

const fn with_key(mut c: Command, modifiers: Modifiers, key: Key) -> Command {
    c.shortcut = Some(KeyboardShortcut::new(modifiers, key));
    c
}

const fn kw(mut c: Command, keywords: &'static str) -> Command {
    c.keywords = keywords;
    c
}

const fn also(mut c: Command, keys: &'static [KeyboardShortcut]) -> Command {
    c.also = keys;
    c
}

/// A key on its own, for the design's tools and shapes.
const fn key(c: Command, key: Key) -> Command {
    with_key(c, Modifiers::NONE, key)
}

const CTRL_SHIFT_TAB: KeyboardShortcut = KeyboardShortcut::new(CMD_SHIFT, Key::Tab);

/// Commands that share their keys, because only one of each pair can run at a time: the
/// sheets' PDF for cards, the design's export for a design.
#[cfg(test)]
const SAME_KEYS: &[(&str, &str)] = &[("file.export", "file.export_design")];

pub const COMMANDS: &[Command] = &[
    with_key(cmd("file.new", "New project", "File", Some("file-plus")), Modifiers::COMMAND, Key::N),
    with_key(
        kw(cmd("file.new_design", "New design", "File", Some("shapes")), "cricut vinyl iron-on sticker paper craft cut shapes own"),
        CMD_SHIFT,
        Key::N,
    ),
    with_key(cmd("file.open", "Open project", "File", Some("folder-open")), Modifiers::COMMAND, Key::O),
    with_key(cmd("file.save", "Save", "File", Some("save")), Modifiers::COMMAND, Key::S),
    with_key(cmd("file.save_as", "Save as", "File", None), CMD_SHIFT, Key::S),
    with_key(kw(cmd("file.export", "Save sheets as PDF", "File", Some("file-down")), "export pdf"), CMD_SHIFT, Key::E),
    with_key(
        kw(
            cmd("file.export_design", "Export the design…", "File", Some("file-output")),
            "save svg dxf pdf png picture vector inkscape illustrator cricut design space laser cad",
        ),
        CMD_SHIFT,
        Key::E,
    ),
    with_key(cmd("file.close", "Close project", "File", Some("x")), Modifiers::COMMAND, Key::W),
    with_key(cmd("app.home", "Home", "View", Some("house")), Modifiers::ALT, Key::Home),
    also(
        with_key(kw(cmd("app.next_tab", "Next tab", "View", Some("chevron-right")), "project switch"), Modifiers::COMMAND, Key::PageDown),
        &[KeyboardShortcut::new(Modifiers::COMMAND, Key::Tab)],
    ),
    also(
        with_key(kw(cmd("app.prev_tab", "Previous tab", "View", Some("chevron-left")), "project switch"), Modifiers::COMMAND, Key::PageUp),
        &[CTRL_SHIFT_TAB],
    ),
    kw(cmd("cards.import_collection", "Import your collection", "Cards", Some("folder-open")), "own owned have manabox moxfield deckbox csv skip"),
    kw(cmd("cards.forget_collection", "Forget your collection", "Cards", Some("x")), "own owned have"),
    kw(cmd("cards.low_ink_copy", "Make a low-ink copy", "Cards", Some("file-plus")), "text proxies playtest save ink cheap black white draft plain"),
    kw(cmd("file.combine", "Combine open projects into a new one", "File", Some("layers")), "merge join run together several"),
    kw(cmd("app.show_setup", "Show the setup checklist", "App", Some("circle-check")), "getting started first steps calibrate"),
    kw(cmd("app.hide_setup", "Hide the setup checklist", "App", Some("x")), "getting started first steps"),
    kw(
        cmd("app.check_updates", "Check for updates", "App", Some("file-down")),
        "update upgrade new version download install release changelog what's new",
    ),
    with_key(cmd("edit.undo", "Undo", "Edit", Some("undo-2")), Modifiers::COMMAND, Key::Z),
    with_key(cmd("edit.redo", "Redo", "Edit", Some("redo-2")), CMD_SHIFT, Key::Z),
    with_key(kw(cmd("edit.delete", "Delete the selection", "Edit", Some("trash-2")), "remove"), Modifiers::NONE, Key::Delete),
    with_key(cmd("edit.select_all", "Select all", "Edit", None), Modifiers::COMMAND, Key::A),
    key(kw(cmd("design.add_square", "Add a square", "Design › Shapes", Some("square")), "rectangle box shape"), Key::Num1),
    key(kw(cmd("design.add_circle", "Add a circle", "Design › Shapes", Some("circle")), "ellipse oval round shape"), Key::Num2),
    key(kw(cmd("design.add_triangle", "Add a triangle", "Design › Shapes", Some("triangle")), "shape"), Key::Num3),
    kw(cmd("design.add_pentagon", "Add a pentagon", "Design › Shapes", Some("pentagon")), "polygon shape"),
    kw(cmd("design.add_hexagon", "Add a hexagon", "Design › Shapes", Some("hexagon")), "polygon shape"),
    kw(cmd("design.add_octagon", "Add an octagon", "Design › Shapes", Some("octagon")), "polygon shape"),
    key(kw(cmd("design.add_star", "Add a star", "Design › Shapes", Some("star")), "shape"), Key::Num4),
    key(kw(cmd("design.add_heart", "Add a heart", "Design › Shapes", Some("heart")), "love valentine shape"), Key::Num5),
    key(kw(cmd("design.add_line", "Add a line", "Design › Shapes", Some("minus")), "score fold straight"), Key::Num6),
    key(kw(cmd("design.add_text", "Add text", "Design", Some("type")), "words letters font type write"), Key::T),
    kw(
        cmd("design.shapes", "Find a shape…", "Design › Shapes", Some("shapes")),
        "library more arrow speech bubble frame banner ribbon badge label flower leaf holiday christmas halloween",
    ),
    kw(
        cmd("design.templates", "Templates…", "Design", Some("package")),
        "box tuck lid envelope folded card gift tag cake topper net deck sleeves dividers tabs counters tokens punch jigsaw puzzle pieces qr code barcode ean code 128 link monogram initials split letter frame papercraft 3d model",
    ),
    kw(
        cmd("design.open_model", "Unfold a 3D model…", "Design", Some("package")),
        "papercraft obj stl 3d model mesh net unfold low poly fold glue tabs pepakura",
    ),
    with_key(
        kw(
            cmd("design.import", "Import a drawing or picture…", "Design", Some("file-up")),
            "open outline vector cut file svg dxf pdf eps postscript ghostscript inkscape illustrator affinity coreldraw cad png jpg jpeg photo image picture obj stl 3d model",
        ),
        Modifiers::COMMAND,
        Key::I,
    ),
    kw(
        cmd("design.scan_drawing", "Scan a drawing…", "Design", Some("scan")),
        "scanner sane epson flatbed paper sketch hand drawn ink trace true size import cut",
    ),
    kw(cmd("design.trace", "Trace the picture", "Design › Pictures", Some("spline")), "outline cut round contour print then cut vector"),
    kw(
        cmd("design.pen_drawing", "Draw the picture with the pen", "Design › Pictures", Some("signature")),
        "photo portrait hatching hatch crosshatch cross stipple stippling dots pointillism one continuous single line tsp spiral pen plotter sketch ink",
    ),
    kw(
        cmd("design.picture_layers", "Make the picture into layers of vinyl", "Design › Pictures", Some("layers")),
        "colours colors trace by colour flatten separate posterise posterize layered decal htv iron-on stack",
    ),
    kw(cmd("design.jigsaw", "Make a jigsaw of the picture…", "Design › Pictures", Some("puzzle")), "puzzle pieces tabs photo print then cut"),
    kw(cmd("design.text_to_letters", "Turn text into letters", "Design › Text", Some("ungroup")), "split separate characters"),
    kw(cmd("design.text_to_shape", "Turn text into a shape", "Design › Text", Some("spline")), "outline convert path"),
    kw(
        cmd("design.text_on_path", "Put the text on the path", "Design › Text", Some("route")),
        "along follow outline shape curve wave circle line bend round",
    ),
    kw(cmd("design.text_off_path", "Take the text off the path", "Design › Text", Some("type")), "straight along follow outline"),
    kw(
        cmd("design.from_list", "Make one for each line…", "Design › Text", Some("list")),
        "list names csv spreadsheet merge mail place cards labels tags copies batch variable data",
    ),
    kw(
        cmd("design.edit_points", "Edit points", "Design", Some("spline-pointer")),
        "nodes vertex vertices anchor bezier curve handles path reshape node editing cricut silhouette",
    ),
    kw(cmd("design.points_done", "Stop editing points", "Design › Points", Some("check")), "done finish nodes"),
    kw(cmd("design.points_corner", "Make the points corners", "Design › Points", Some("chevron-up")), "nodes sharp cusp handles"),
    kw(cmd("design.points_smooth", "Make the points smooth", "Design › Points", Some("square-round-corner")), "nodes round symmetric handles"),
    kw(cmd("design.points_straight", "Make the lines between the points straight", "Design › Points", Some("slash")), "segments nodes"),
    kw(cmd("design.points_curved", "Make the lines between the points curved", "Design › Points", Some("spline")), "segments nodes bezier bend"),
    kw(cmd("design.points_split", "Split the outline at the points", "Design › Points", Some("unlink-2")), "break open cut nodes"),
    kw(cmd("design.points_join", "Join the two end points", "Design › Points", Some("link-2")), "close connect nodes"),
    key(kw(cmd("design.select_tool", "Select tool", "Design › Tools", Some("mouse-pointer-2")), "arrow pointer move pick"), Key::V),
    key(
        kw(
            cmd("design.pen", "Pen", "Design › Tools", Some("pen-tool")),
            "draw line curve bezier path points nodes polygon outline own shape cricut silhouette inkscape",
        ),
        Key::P,
    ),
    key(kw(cmd("design.freehand", "Freehand", "Design › Tools", Some("signature")), "draw sketch pencil hand doodle stroke scribble line"), Key::F),
    key(
        kw(
            cmd("design.symmetry", "Symmetry on or off", "Design › Tools", Some("snowflake")),
            "mirror kaleidoscope mandala snowflake radial rotational repeat centre center draw",
        ),
        Key::S,
    ),
    kw(cmd("design.weld", "Weld", "Design › Combine", Some("merge")), "join fuse union merge outline overlap cricut silhouette"),
    kw(cmd("design.unite", "Unite", "Design › Combine", Some("blend")), "join union merge combine"),
    kw(cmd("design.subtract", "Subtract", "Design › Combine", Some("copy-minus")), "cut out punch knock minus difference remove"),
    kw(cmd("design.intersect", "Intersect", "Design › Combine", Some("crop")), "overlap common keep crop"),
    kw(cmd("design.exclude", "Exclude", "Design › Combine", Some("copy-x")), "xor overlap leave out remove"),
    kw(cmd("design.slice", "Slice", "Design › Combine", Some("slice")), "cut divide split pieces knife line"),
    kw(cmd("design.uncombine", "Uncombine", "Design › Combine", Some("split")), "take apart separate break"),
    kw(cmd("design.offset", "Offset", "Design", Some("square-square")), "outline border sticker shadow grow shrink inset outset layer"),
    kw(cmd("design.stencil", "Stencil: add bridges", "Design", Some("spray-can")), "bridges islands middles letters hold sheet spray paint"),
    kw(
        cmd("design.seam_allowance", "Seam allowance", "Design", Some("scissors")),
        "sewing pattern piece fabric seam allowance notch notches grain line mirrored cut 2 dressmaking quilting",
    ),
    kw(
        cmd("design.symmetric_copies", "Make symmetric copies of the selection", "Design", Some("snowflake")),
        "symmetry mirror kaleidoscope mandala snowflake radial rotate round centre center copies",
    ),
    kw(
        cmd("design.repeat", "Repeat the selection…", "Design", Some("grid-3x3")),
        "array copies grid rows columns circle radial round mandala wreath border pattern brick honeycomb step",
    ),
    kw(
        cmd("design.show_every_piece", "Show every piece of the outline", "Design › Contour", Some("eye")),
        "contour left out hidden holes bring back restore",
    ),
    kw(cmd("design.rhinestones", "Make a rhinestone template", "Design", Some("layout-grid")), "stones holes punch hotfix bling"),
    with_key(kw(cmd("design.duplicate", "Duplicate", "Design", Some("copy")), "copy clone again"), Modifiers::COMMAND, Key::D),
    with_key(cmd("design.group", "Group", "Design", Some("group")), Modifiers::COMMAND, Key::G),
    with_key(cmd("design.ungroup", "Ungroup", "Design", Some("ungroup")), CMD_SHIFT, Key::G),
    kw(cmd("design.attach", "Attach: cut where they are on the mat", "Design", Some("link")), "keep place position together mats"),
    kw(cmd("design.detach", "Detach", "Design", Some("unlink")), "let go mats arrange"),
    kw(cmd("design.flip_across", "Flip across", "Design", Some("flip-horizontal-2")), "mirror horizontal reverse"),
    kw(cmd("design.flip_down", "Flip down", "Design", Some("flip-vertical-2")), "mirror vertical upside"),
    kw(cmd("design.align_left", "Align left edges", "Design › Align", Some("align-start-vertical")), "line up"),
    kw(cmd("design.align_centre", "Centre across", "Design › Align", Some("align-center-vertical")), "center line up middle horizontal"),
    kw(cmd("design.align_right", "Align right edges", "Design › Align", Some("align-end-vertical")), "line up"),
    kw(cmd("design.align_top", "Align top edges", "Design › Align", Some("align-start-horizontal")), "line up"),
    kw(cmd("design.align_middle", "Centre down", "Design › Align", Some("align-center-horizontal")), "center line up middle vertical"),
    kw(cmd("design.align_bottom", "Align bottom edges", "Design › Align", Some("align-end-horizontal")), "line up"),
    kw(cmd("design.distribute_across", "Space evenly across", "Design › Align", Some("align-horizontal-distribute-center")), "distribute gaps"),
    kw(cmd("design.distribute_down", "Space evenly down", "Design › Align", Some("align-vertical-distribute-center")), "distribute gaps"),
    kw(cmd("design.front", "Bring to front", "Design › Arrange", Some("bring-to-front")), "top order layer raise"),
    with_key(
        kw(cmd("design.forward", "Bring forward", "Design › Arrange", Some("arrow-up")), "order layer raise"),
        Modifiers::COMMAND,
        Key::CloseBracket,
    ),
    with_key(
        kw(cmd("design.backward", "Send backward", "Design › Arrange", Some("arrow-down")), "order layer lower"),
        Modifiers::COMMAND,
        Key::OpenBracket,
    ),
    kw(cmd("design.back", "Send to back", "Design › Arrange", Some("send-to-back")), "bottom order layer lower"),
    kw(cmd("design.nest", "Nest shapes to save material", "Design", Some("layout-dashboard")), "pack fit close together waste arrange"),
    kw(cmd("design.snap", "Snap on or off", "Design", Some("magnet")), "grid guides align"),
    kw(cmd("design.show_guides", "Show the guides", "Design › Guides", Some("eye")), "hide on off ruler lines snap"),
    kw(cmd("design.lock_guides", "Lock the guides", "Design › Guides", Some("lock")), "unlock fix ruler lines"),
    kw(cmd("design.clear_guides", "Clear the guides", "Design › Guides", Some("eraser")), "remove delete ruler lines"),
    kw(cmd("design.units", "Measure in inches or millimetres", "Design", Some("ruler")), "units mm in imperial metric"),
    kw(cmd("design.toggle_print", "Print the selection, then cut it out", "Design", Some("printer")), "print then cut colour fill inkjet sticker"),
    kw(cmd("design.print", "Print the design", "Print", Some("printer")), "print then cut page registration marks inkjet"),
    kw(cmd("design.save_pdf", "Save the design's page as PDF", "Print", Some("file-down")), "export print then cut page registration marks"),
    kw(cmd("design.print_page", "Print one page again", "Print", Some("printer")), "reprint spoiled page design several pages"),
    kw(cmd("design.flatten", "Flatten: print as one, cut only round it", "Design", Some("layers")), "merge combine sticker print then cut outline"),
    kw(cmd("design.unflatten", "Unflatten", "Design", Some("ungroup")), "separate split apart flattened"),
    kw(cmd("design.pattern_picture", "Fill with a picture, repeated", "Design", Some("image")), "pattern tile texture print"),
    kw(cmd("design.fill_sheet", "Fill the page with copies of the selection", "Print", Some("layout-grid")), "sticker sheet grid repeat copies"),
    with_key(cmd("view.fit", "Fit the mat in the window", "View", Some("maximize")), Modifiers::COMMAND, Key::Num0),
    also(
        with_key(cmd("view.zoom_in", "Zoom in", "View", Some("zoom-in")), Modifiers::COMMAND, Key::Plus),
        &[KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals)],
    ),
    with_key(cmd("view.zoom_out", "Zoom out", "View", Some("zoom-out")), Modifiers::COMMAND, Key::Minus),
    with_key(kw(cmd("mode.cards", "Cards", "Step 1", Some("layout-grid")), "design"), Modifiers::ALT, Key::Num1),
    with_key(cmd("mode.print", "Print", "Step 2", Some("printer")), Modifiers::ALT, Key::Num2),
    with_key(cmd("mode.cut", "Cut", "Step 3", Some("scissors")), Modifiers::ALT, Key::Num3),
    kw(
        cmd("cards.add_deck", "Add cards from a deck list or link", "Cards", Some("clipboard-paste")),
        "scryfall moxfield cube cobra url paste import decklist",
    ),
    kw(cmd("cards.add_images", "Add card images", "Cards", Some("image-plus")), "files png jpg import"),
    kw(
        cmd("cards.import_file", "Import a card list file", "Cards", Some("folder-open")),
        "csv txt dec spreadsheet collection export manabox deckbox archidekt moxfield dragon shield tcgplayer",
    ),
    with_key(kw(cmd("cards.search", "Search Scryfall", "Cards", Some("search")), "find card lookup printing"), Modifiers::COMMAND, Key::F),
    kw(cmd("cards.remove", "Remove selected card", "Cards", Some("trash-2")), "delete"),
    kw(cmd("cards.choose_printing", "Choose printing of selected card", "Cards", Some("layers")), "set edition version art"),
    kw(cmd("cards.choose_printings", "Choose printings Scryfall picked", "Cards", Some("layers")), "set edition version art default unspecified"),
    cmd("cards.replace_image", "Replace image of selected card", "Cards", Some("replace")),
    kw(cmd("cards.reprint", "Reprint selected card", "Cards", Some("printer")), "again misprint miscut redo"),
    kw(cmd("cards.open_reprints", "Open Reprints", "Cards", Some("printer")), "again misprint miscut redo"),
    kw(cmd("cards.add_tokens", "Add the tokens these cards make", "Cards", Some("plus")), "emblem treasure clue food monarch dungeon"),
    kw(
        cmd("cards.offline", "Download cards for offline use", "Cards", Some("download")),
        "offline internet wifi set cube travel plane trip no connection downloaded update remove",
    ),
    kw(cmd("cards.make_card", "Make a playtest card", "Cards", Some("file-plus")), "custom spoiler cube design own homebrew"),
    kw(cmd("cards.edit_card", "Change the selected playtest card", "Cards", Some("pencil")), "edit custom spoiler cube design own homebrew"),
    kw(cmd("cards.check_deck", "Check the deck for changes", "Cards", Some("rotate-cw")), "update sync reimport changed new added cut moxfield"),
    kw(cmd("cards.fill_tokens", "Fill the last sheet with tokens", "Cards", Some("layout-grid")), "empty spots gaps spare emblem treasure"),
    kw(cmd("cards.fill_reprints", "Fill the last sheet from Reprints", "Cards", Some("layout-grid")), "empty spots gaps again misprint miscut"),
    kw(cmd("cards.fill_copies", "Fill the last sheet with the selected card", "Cards", Some("layout-grid")), "empty spots gaps spare copies extra"),
    kw(cmd("cards.deck_box", "Make a deck box for this deck", "Cards", Some("package")), "tuck box case sleeves sleeved double template"),
    kw(cmd("cards.dividers", "Make card dividers for this deck", "Cards", Some("bookmark")), "tabs sort set colour color binder box print template"),
    kw(
        cmd("cards.export_list", "Export card list", "Cards", Some("file-output")),
        "moxfield archidekt mtggoldfish tappedout deckstats aetherhub cube cobra csv copy text deck",
    ),
    kw(cmd("cards.clear", "Remove all cards", "Cards", Some("trash-2")), "clear empty"),
    with_key(cmd("sheet.next", "Next sheet", "View", Some("chevron-right")), Modifiers::NONE, Key::PageDown),
    with_key(cmd("sheet.prev", "Previous sheet", "View", Some("chevron-left")), Modifiers::NONE, Key::PageUp),
    with_key(cmd("print.print", "Print sheets", "Print", Some("printer")), Modifiers::COMMAND, Key::P),
    cmd("print.refresh", "Look for printers again", "Print", Some("rotate-cw")),
    kw(cmd("print.sheet", "Print this sheet", "Print", Some("printer")), "one single current"),
    kw(cmd("print.range", "Print the chosen sheets", "Print", Some("printer")), "some range from to rest again jam"),
    kw(cmd("print.backs", "Print card backs", "Print", Some("printer")), "back side duplex reverse"),
    kw(cmd("print.backs_sheet", "Print this sheet's back", "Print", Some("printer")), "back side duplex reverse one single current"),
    kw(
        cmd("print.backs_range", "Print the chosen sheets' backs", "Print", Some("printer")),
        "back side duplex reverse some range from to rest again jam",
    ),
    kw(cmd("print.color_test", "Print a colour test", "Print", Some("printer")), "color brightness contrast saturation calibrate dark"),
    kw(cmd("print.reset_color", "Reset brightness, contrast and saturation", "Print", Some("rotate-cw")), "color colour sliders"),
    kw(cmd("print.measure", "Measure colour with a scanner", "Print", Some("scan")), "color calibrate chart scanner lamp paper real cards"),
    kw(cmd("print.forget_measurement", "Forget the measured colour", "Print", Some("x")), "color calibrate scanner reset"),
    kw(cmd("print.add_paper", "Add a paper", "Print", Some("plus")), "card stock paper type media new"),
    kw(cmd("print.remove_paper", "Forget this paper", "Print", Some("trash-2")), "card stock paper delete remove"),
    kw(cmd("print.restore_paper", "Bring back the paper just forgotten", "Print", Some("undo-2")), "card stock paper undo restore"),
    kw(cmd("print.back_image", "Choose a card back image", "Print", Some("image")), "custom back"),
    kw(cmd("print.back_test_front", "Print back alignment test: front", "Print › Card backs", Some("printer")), "duplex offset nudge line up"),
    kw(cmd("print.back_test_back", "Print back alignment test: back", "Print › Card backs", Some("printer")), "duplex offset nudge line up"),
    kw(cmd("print.back_test_pdf", "Save back alignment test as PDF", "Print › Card backs", Some("ruler")), "duplex offset nudge line up"),
    kw(cmd("cut.sheet", "Cut sheet", "Cut", Some("scissors")), "cameo silhouette"),
    kw(cmd("cut.design", "Cut the design", "Cut", Some("scissors")), "cameo silhouette shapes vinyl"),
    kw(cmd("cut.texture", "Press the texture", "Cut", Some("stamp")), "textured foil emboss stylus grooves gold"),
    kw(cmd("cut.test_press", "Test press on a spare piece", "Cut", Some("stamp")), "textured foil swatch try stylus force"),
    kw(cmd("cut.foil_cards", "Cut the foil cards", "Cut", Some("scissors")), "textured foil sticker card stock"),
    cmd("cut.stop", "Stop cutting", "Cut", Some("x")),
    kw(cmd("cut.go_on", "Continue cutting after the marks", "Cut", Some("check")), "sticky note pause resume"),
    kw(cmd("cut.test", "Test cut on blank paper", "Cut", Some("scissors")), "cameo silhouette try blade force check"),
    kw(cmd("cut.test_kiss", "Test kiss cut on a spare piece", "Cut", Some("scissors")), "sticker paper backing try blade force check"),
    kw(cmd("cut.refresh", "Look for the cutter again", "Cut", Some("rotate-cw")), "usb bluetooth cameo connect"),
    kw(cmd("cut.dry_run", "Dry run on or off", "Cut › Cutter", Some("scissors")), "simulate pretend try without a cutter nothing sent"),
    kw(cmd("cut.history", "Cut history", "Cut", Some("list")), "past jobs log notes settings again csv export prints done"),
    kw(cmd("cut.calibration_pdf", "Save calibration sheet as PDF", "Cut › Calibration", Some("ruler")), "offset alignment"),
    kw(cmd("cut.calibration_print", "Print calibration sheet", "Cut › Calibration", Some("printer")), "offset alignment"),
    kw(cmd("cut.calibration_cut", "Cut calibration sheet", "Cut › Calibration", Some("scissors")), "offset alignment"),
    with_key(kw(cmd("app.settings", "Settings", "App", Some("settings")), "appearance theme dark light"), Modifiers::COMMAND, Key::Comma),
    kw(cmd("help.workflow", "How print and cut works", "Help", Some("circle-help")), "guide tutorial steps"),
    kw(
        cmd("help.walkthrough", "Set up the cutter and printer", "Help", Some("list")),
        "hardware checklist walkthrough first runs cameo alpha epson et-2980 bluetooth guide step by step test results",
    ),
    kw(cmd("help.walkthrough_export", "Export the hardware checklist", "Help", Some("file-down")), "results filled in markdown json setup save"),
    also(
        with_key(
            kw(cmd("help.shortcuts", "Keyboard shortcuts", "Help", Some("keyboard")), "keys list help accessibility"),
            Modifiers::SHIFT,
            Key::Questionmark,
        ),
        &[KeyboardShortcut::new(Modifiers::NONE, Key::F1), KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash)],
    ),
    also(
        with_key(
            kw(cmd("app.text_larger", "Larger text", "View", Some("zoom-in")), "zoom bigger font size scale read accessibility"),
            CMD_ALT,
            Key::Plus,
        ),
        &[KeyboardShortcut::new(CMD_ALT, Key::Equals)],
    ),
    with_key(kw(cmd("app.text_smaller", "Smaller text", "View", Some("zoom-out")), "zoom font size scale"), CMD_ALT, Key::Minus),
    with_key(kw(cmd("app.text_usual", "Text at its usual size", "View", Some("type")), "zoom reset font size scale 100"), CMD_ALT, Key::Num0),
];

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// Icons drawn anywhere in the app (checked by a test).
#[cfg(test)]
pub const ICONS_USED: &[&str] = &[
    "search",
    "chevron-down",
    "chevron-right",
    "chevron-left",
    "plus",
    "minus",
    "trash-2",
    "image-plus",
    "image",
    "layers",
    "printer",
    "scissors",
    "settings",
    "folder-open",
    "save",
    "x",
    "check",
    "circle-check",
    "triangle-alert",
    "info",
    "house",
    "file-plus",
    "file-down",
    "file-output",
    "scan",
    "gauge",
    "clipboard-paste",
    "replace",
    "pencil",
    "ruler",
    "rotate-cw",
    "layout-grid",
    "undo-2",
    "redo-2",
    "circle-help",
    "shapes",
    "square",
    "circle",
    "triangle",
    "pentagon",
    "hexagon",
    "octagon",
    "star",
    "heart",
    "copy",
    "group",
    "ungroup",
    "flip-horizontal-2",
    "flip-vertical-2",
    "align-start-vertical",
    "align-center-vertical",
    "align-end-vertical",
    "align-start-horizontal",
    "align-center-horizontal",
    "align-end-horizontal",
    "align-horizontal-distribute-center",
    "align-vertical-distribute-center",
    "bring-to-front",
    "send-to-back",
    "arrow-up",
    "arrow-down",
    "eye",
    "eye-off",
    "lock",
    "lock-open",
    "magnet",
    "maximize",
    "zoom-in",
    "zoom-out",
    "type",
    "bold",
    "italic",
    "align-left",
    "align-center",
    "align-right",
    "spline",
    "file-up",
    "stamp",
    "layout-dashboard",
    "merge",
    "blend",
    "copy-minus",
    "crop",
    "copy-x",
    "slice",
    "split",
    "square-square",
    "spray-can",
    "link",
    "unlink",
    "package",
    "grid-3x3",
    "bookmark",
    "spline-pointer",
    "chevron-up",
    "square-round-corner",
    "slash",
    "unlink-2",
    "link-2",
    "mouse-pointer-2",
    "pen-tool",
    "signature",
    "snowflake",
    "route",
    "eraser",
    "list",
    "puzzle",
    "keyboard",
    "download",
    "wifi-off",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_shortcuts_are_unique() {
        let keys = |c: &Command| c.shortcut.into_iter().chain(c.also.iter().copied()).collect::<Vec<_>>();
        for (i, a) in COMMANDS.iter().enumerate() {
            for b in COMMANDS.iter().skip(i + 1) {
                assert_ne!(a.id, b.id);
                if SAME_KEYS.contains(&(a.id, b.id)) {
                    continue;
                }
                for k in keys(a) {
                    assert!(!keys(b).contains(&k), "{} and {}", a.id, b.id);
                }
            }
        }
    }

    #[test]
    fn shared_commands_use_the_shared_keys() {
        for c in COMMANDS {
            if let Some(shared) = craft_ui::shortcuts::for_command(c.id) {
                assert_eq!(c.shortcut, Some(shared), "{}", c.id);
            }
        }
    }

    #[test]
    fn command_icons_are_listed() {
        for c in COMMANDS {
            if let Some(i) = c.icon {
                assert!(ICONS_USED.contains(&i), "{} uses {i}", c.id);
            }
        }
    }
}
