use crate::model::Action;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Mode {
    Background,
    #[default]
    Actors,
    Capture,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Page {
    #[default]
    General,
    Display,
    Studio,
    Output,
    Dlc(Option<usize>),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Setting {
    Language(usize),
    Vsync,
    Shadows,
    Pets,
    Gems,
    LowPerformance,
    Photo,
    Gif,
    Fps,
    Colors,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Prompt {
    Create,
    Import,
    Dlc,
    Export,
    Rename,
    Find,
    Search,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Modal {
    #[default]
    Closed,
    Settings(Page),
    Project,
    Leave,
    Color,
    Equipment,
    Outfit,
    Emote,
    Delete,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    X,
    Depth,
    Height,
    Size,
    Angle,
    Target,
    Shadow,
    PetX,
    PetY,
    Level,
    Time,
    Speed,
    Tint(usize),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Section {
    #[default]
    Motion,
    Transform,
    Pet,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Format {
    #[default]
    Photo,
    Gif,
    Psd,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Msg {
    Back,
    Dialog(Modal),
    Set(Setting),
    Prompt(Prompt),
    Refresh,
    ProbeEncoder,
    ResetOutput,
    RemoveDlc(usize),
    Select(usize),
    Open,
    Save,
    SaveLeave,
    Discard,
    Hide,
    Mode(Mode),
    Format(Format),
    Actor(usize),
    Add,
    Delete,
    Scene(usize),
    Section(Section),
    Mirror,
    PetMirror,
    Reference,
    Preset(Action),
    Pause,
    Loop,
    PickTint(bool, u16, u16),
    Adjust(Field),
    Gear(usize),
    UseConfigured,
    Ratio,
    Watermark,
    Transparent,
    Photo,
    Gif,
    Psd,
    Layers,
    Dress,
    Category(usize),
    Group(usize),
    Room(bool),
    Species(usize),
    LabPage(bool),
    TogglePanel(bool),
    Item(usize),
    Clear,
    Cycle(isize),
}
