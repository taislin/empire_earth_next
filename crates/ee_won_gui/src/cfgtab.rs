//! WONGUI's table-shaped resource-config handlers as one table reader (R6 WON round 39).
//!
//! A config handler (`MSButtonConfig::Virtual24` and 48 others, ComponentConfig's, WONSkinConfig's, FontConfig's and ImageConfig's among them: the MS controls' configs, the scroll and list
//! configs, the skinned WON configs, the simple components') compared the instruction with its keys (guiconf's
//! tables) and, for the key that matched, read its arguments in order (`ReadInt`, `EnsureComma`, `ReadBool`, ...)
//! and called one setter or a few. Those reads and calls are the programs here, one per key of each handler, in the
//! handlers' order. The C++ host keeps what needs the live objects: each read (`ReadInt`'s expressions over live
//! components, the font, image, sound and component lookups, the typed component checks) fills a frame of values on
//! the C++ side, and each setter is one case of the host's apply over that frame (`table << 8 | setter`). The name
//! reads (flags, states, quadrants, sort types, ...) match the last string read against guiconf's name tables here
//! and put the value the original assigned into the frame, or have the host throw the original's message.
//!
//! A read, a comma or a setter that throws in the C++ stops the program: the host keeps the exception and rethrows
//! it after `ee_won_cfg_tab_run` returns, so no C++ exception crosses this code.
//!
//! `ButtonConfig::HandleButtonFlags` tested the name index 5 twice (WantDefault); the second test could never match.
//! The flag table maps each name once, so the program keeps the original's behaviour without the dead test.

use std::ffi::c_void;

use crate::guiconf::*;

/// A read the host makes into its frame.
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EeWonCfgRead {
    /// `ReadInt()` (an expression) into the ints.
    Int = 0,
    /// `ReadBool()` into the ints.
    Bool = 1,
    /// `ReadColor()` into the ints.
    Color = 2,
    /// `ReadChar()` into the ints.
    Char = 3,
    /// `ReadVertAlign()` into the ints.
    VertAlign = 4,
    /// `ReadHorzAlign()` into the ints.
    HorzAlign = 5,
    /// `ReadString(false)` into the strings.
    Str = 6,
    /// `ReadFlag(&on)` (on starting true): the flag into the strings, on into the ints.
    Flag = 7,
    /// `ReadFont()` into the fonts.
    Font = 8,
    /// `ReadImage(false)` into the images.
    Image = 9,
    /// `ReadSound()`.
    Sound = 10,
    /// `ReadBackground()`.
    Background = 11,
    /// `ReadSelectionColor()`.
    SelColor = 12,
    /// `ReadComponent()` into the components.
    Comp = 13,
    /// `SafeConfigGetComponent<Container*>(ReadComponent(),"Container")` into the components.
    Container = 14,
    /// The same as a Button.
    Button = 15,
    /// The same as a Scroller.
    Scroller = 16,
    /// The same as a MultiListArea.
    MultiListArea = 17,
    /// `dynamic_cast<ScrollArea*>(ReadComponent())`, "Expecting ScrollArea" when it is not one.
    ScrollArea = 18,
    /// WONFrameValueConfig's frame value (an image, one or four borders).
    Frame = 19,
    /// `ReadCursor()`.
    Cursor = 20,
    /// `ReadDirection()` into the ints.
    Direction = 21,
    /// `ReadStandardCursor()` into the ints.
    StdCursor = 22,
    /// `SafeConfigGetComponent<LayoutPoint*>(ReadComponent(),"LayoutPoint")` into the components.
    LayoutPoint = 23,
    /// `ReadString(true)` (a word: it stops at whitespace) into the strings' first slot, alone.
    Word = 24,
    /// `ReadRawImage()` into the frame's raw image.
    RawImage = 25,
    /// `ReadRawString(false)` into the raw strings.
    RawStr = 26,
}

/// The host: the C++ config's reads, its frame and its setters. Every callback that can throw catches and keeps
/// the exception and answers false.
pub struct EeWonCfgTabHost {
    pub ctx: *mut c_void,
    /// A read into the frame.
    pub read: fn(ctx: *mut c_void, kind: EeWonCfgRead) -> bool,
    /// `EnsureComma()` (a host without `cc`).
    pub comma: Option<fn(ctx: *mut c_void) -> bool>,
    /// `EndOfString()` (it skips whitespace; a host without `cc`).
    pub end: Option<fn(ctx: *mut c_void) -> bool>,
    /// The frame's string `slot`: its units (`mText`), their count and size.
    pub text: fn(ctx: *mut c_void, slot: i32, len: *mut u16, unit: *mut u32) -> *const c_void,
    /// A value into the frame's ints.
    pub push: fn(ctx: *mut c_void, value: i32),
    /// The setter `table << 8 | n` over the frame.
    pub apply: fn(ctx: *mut c_void, setter: i32) -> bool,
    /// Keep a ConfigObjectException of `len` bytes of `msg`, then the frame's string `slot` narrowed (none if < 0).
    pub fail: fn(ctx: *mut c_void, msg: *const u8, len: usize, slot: i32),
    /// Empty the frame.
    pub clear: fn(ctx: *mut c_void),
    /// The frame's int `slot` (a value a read or a setter put there).
    pub peek: fn(ctx: *mut c_void, slot: i32) -> i32,
    /// A value of the frame for the setters made in Rust (cfgset.rs): an int, a count or an object's address.
    pub arg: fn(ctx: *mut c_void, what: crate::cfgset::EeWonCfgArg, slot: i32) -> isize,
    /// The config's own Rust object (compcfg.rs `EeWonCompCfg`): the value reads, commas and ends are made on it here
    /// (R6 WON lobby and network round 39). NULL: the host makes every read (the drivers' worlds).
    pub cc: *mut c_void,
    /// The frame compcfg.rs's host ops keep a thrown exception in (the C++ rethrows it when the run fails without a
    /// message of its own).
    pub cc_frame: *mut c_void,
    /// Where a read made here goes in the C++ frame: for a string (`Str`, `Flag`: the next slot; `Word`: the first,
    /// alone) and the selection colour the address to write; the raw image's reference and the standard cursor are
    /// handed over as `value`.
    pub put: Option<fn(ctx: *mut c_void, kind: EeWonCfgRead, value: isize) -> isize>,
}

/// What a name read does with a name its table does not hold.
#[derive(Clone, Copy, Debug)]
pub enum Miss {
    /// Throw the message followed by the name.
    Throw(&'static [u8]),
    /// Throw the message alone.
    Bare(&'static [u8]),
    /// Do nothing more (the entry is handled).
    Skip,
    /// The value instead.
    Value(i32),
}

/// One step of a program.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    /// A read.
    R(EeWonCfgRead),
    /// `EnsureComma()`.
    C,
    /// The setter `n` of the program's table.
    S(u8),
    /// A constant into the ints.
    K(i32),
    /// The last string read, by the name table: the value at its place into the ints.
    N(i32, &'static [i32], Miss),
    /// To the step if `EndOfString()` (255: the end).
    Je(u8),
    /// To the step.
    J(u8),
    /// To the step if the last string read is empty.
    Jz(u8),
    /// Empty the frame (a loop's next turn).
    X,
    /// A handler written out (`NATIVE`): its reads and setters in the original's order.
    F(u8),
}

use EeWonCfgRead as Rd;
use Op::*;

const END: u8 = 255;
const I: Op = R(Rd::Int);
const B: Op = R(Rd::Bool);
const COL: Op = R(Rd::Color);
const STR: Op = R(Rd::Str);
const IMG: Op = R(Rd::Image);
const COMP: Op = R(Rd::Comp);

/// A text-item list: `while(!EndOfString()) { add(ReadString(false)); if(!EndOfString()) EnsureComma(); }`.
const fn items(s: u8) -> [Op; 7] {
    [Je(END), X, STR, S(s), Je(0), C, J(0)]
}
/// A flag list: `for(;;) { on=true; f=ReadFlag(&on); if(f.length()==0) break; set(value(f),on); }`.
const fn flags(t: i32, v: &'static [i32], m: &'static [u8], s: u8) -> [Op; 6] {
    [X, R(Rd::Flag), Jz(END), N(t, v, Miss::Throw(m)), S(s), J(0)]
}

const LIST_FLAGS: &[i32] = &[2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000];
const SORT_TYPES: &[i32] = &[0, 1, 2];
const SORT_TYPE: Op =
    N(EE_WON_CFG_NAMES_LISTAREACONFIG_READSORTTYPE_NAME, SORT_TYPES, Miss::Bare(b"Invalid list sort type."));
const QUADRANT: Op = N(
    EE_WON_CFG_NAMES_SPLITTERCONFIG_READQUADRANT_ASTR,
    &[1, 4, 2, 8, 3, 6, 9, 12],
    Miss::Throw(b"Invalid quadrant: "),
);
const SPLITTER: Op = N(
    EE_WON_CFG_NAMES_SPLITTERCONFIG_READSPLITTERTYPE_ASTR,
    &[5, 10, 0x15, 0x25, 0x4a, 0x8a, 0x10f],
    Miss::Throw(b"Invalid splitter type: "),
);
const CONDITION: Op = N(
    EE_WON_CFG_NAMES_SCROLLBARSCROLLERCONFIG_GETSCROLLBARCONDITION_CONDITION,
    &[0, 1, 2],
    Miss::Throw(b"Invalid scrollbar condition: "),
);

/// WONSkinConfig::ReadVert: "Vert" (any case) is 1, any other word 0.
const VERT: Op = N(EE_WON_CFG_NAMES_WONSKINCONFIG_READVERT_TEXT, &[1], Miss::Value(0));
const COMPONENT_FLAGS: &[i32] = &[0x1, 0x8, 0x20, 0x40, 0x80, 0x100, 0x200, 0x800, 0x1000, 0x4000, 0x2000, 0x20000];

/// ContainerConfig's same-size layouts: the layout made (setter `s`), then a component list added to it, then the
/// layout to the container under the current layout id (the setters take each component as they use it).
const fn same(s: u8) -> [Op; 7] {
    [S(s), COMP, S(20), Je(6), C, J(1), S(21)]
}
/// The centre layouts: the box read, the layout made, `, component` pairs added, the layout to the container.
const fn center(s: u8) -> [Op; 8] {
    [COMP, S(s), Je(7), C, COMP, S(20), J(2), S(21)]
}
/// The space-evenly layouts: the box and two pads, the layout made, a component list (it may be empty) added.
const fn space(s: u8) -> [Op; 14] {
    [COMP, C, I, C, I, C, S(s), Je(13), COMP, S(20), Je(13), C, J(7), S(21)]
}

/// The handlers: (key table, the program of each key in the table's order).
#[rustfmt::skip]
static PROGRAMS: &[(i32, &[&[Op]])] = &[
    // ButtonConfig::Virtual24: BUTTONFLAGS TEXT SETCHECK CLICKSOUND FITTEXT
    (EE_WON_CFG_KEYS_BUTTONCONFIG_VIRTUAL24_ININSTRUCTION, &[
        &flags(EE_WON_CFG_NAMES_BUTTONCONFIG_HANDLEBUTTONFLAGS_FLAG, &[1, 2, 4, 8, 0x40, 0x400, 0x100, 0x200], b"Unknown button flag", 0),
        &[STR, S(1)], &[B, S(2)], &[R(Rd::Sound), S(3)], &[S(4)],
    ]),
    // MSButtonConfig: FONT TEXTCOLOR VERTALIGN HORZALIGN TRANSPARENT ADJUSTHEIGHTTOFITTEXT WRAP INCREMENTHORZTEXTPAD INCREMENTVERTEXTPAD
    (EE_WON_CFG_KEYS_MSBUTTONCONFIG_VIRTUAL24_KEY, &[
        &[R(Rd::Font), S(0)], &[COL, S(1)], &[R(Rd::VertAlign), S(2)], &[R(Rd::HorzAlign), S(3)], &[B, S(4)], &[B, S(5)],
        &[B, S(6)], &[I, C, I, S(7)], &[I, C, I, S(8)],
    ]),
    // MSArrowButtonConfig: DIRECTION (Up Down Left Right; another word is ignored)
    (EE_WON_CFG_KEYS_MSARROWBUTTONCONFIG_VIRTUAL24_KEY, &[
        &[STR, N(EE_WON_CFG_NAMES_MSARROWBUTTONCONFIG_VIRTUAL24_DIRECTION, &[2, 3, 0, 1], Miss::Skip), S(0)],
    ]),
    // MSTabButtonConfig: LOWERAMOUNT
    (EE_WON_CFG_KEYS_MSTABBUTTONCONFIG_VIRTUAL24_KEY, &[&[I, S(0)]]),
    // MS3DFrameConfig: FRAMETYPE UP
    (EE_WON_CFG_KEYS_MS3DFRAMECONFIG_VIRTUAL24_KEY, &[&[I, S(0)], &[B, S(1)]]),
    // MSComboBoxConfig: DRAWFRAME
    (EE_WON_CFG_KEYS_MSCOMBOBOXCONFIG_VIRTUAL24_KEY, &[&[B, S(0)]]),
    // MSScrollbarConfig: TRANSPARENT
    (EE_WON_CFG_KEYS_MSSCROLLBARCONFIG_VIRTUAL24_KEY, &[&[B, S(0)]]),
    // MSEtchedFrameGroupConfig: TITLE CONTAINEDCOMPONENT
    (EE_WON_CFG_KEYS_MSETCHEDFRAMEGROUPCONFIG_VIRTUAL24_KEY, &[&[STR, S(0)], &[COMP, S(1)]]),
    // MSTabCtrlConfig: TRANSPARENT ADDSTANDARDTAB
    (EE_WON_CFG_KEYS_MSTABCTRLCONFIG_VIRTUAL24_KEY, &[&[B, S(0)], &[STR, C, R(Rd::Container), S(1)]]),
    // MSScrollContainerConfig: DRAWFRAME DRAW3DFRAME TRANSPARENT
    (EE_WON_CFG_KEYS_MSSCROLLCONTAINERCONFIG_VIRTUAL24_KEY, &[&[B, S(0)], &[B, S(1)], &[B, S(2)]]),
    // MSHeaderControlConfig: SETSTANDARDCOLUMN
    (EE_WON_CFG_KEYS_MSHEADERCONTROLCONFIG_VIRTUAL24_KEY, &[&[I, C, STR, S(0)]]),
    // MSListCtrlConfig: HEADERHEIGHT
    (EE_WON_CFG_KEYS_MSLISTCTRLCONFIG_VIRTUAL24_KEY, &[&[I, S(0)]]),
    // PercentLayoutConfig: REF LEFT RIGHT TOP BOTTOM (a reference per edge), PX PY PW PH LP TP RP BP (a parameter)
    (EE_WON_CFG_KEYS_PERCENTLAYOUTCONFIG_VIRTUAL24_INSTRUCTION, &[
        &[K(0), COMP, S(0)], &[K(0), COMP, S(0)], &[K(1), COMP, S(0)], &[K(2), COMP, S(0)], &[K(3), COMP, S(0)],
        &[K(0), I, S(1)], &[K(1), I, S(1)], &[K(2), I, S(1)], &[K(3), I, S(1)],
        &[K(4), I, S(1)], &[K(5), I, S(1)], &[K(6), I, S(1)], &[K(7), I, S(1)],
    ]),
    // ColorSchemeConfig: the 17 standard colours
    (EE_WON_CFG_KEYS_COLORSCHEMECONFIG_VIRTUAL24_INSTRUCTION, &[
        &[K(0), COL, S(0)], &[K(1), COL, S(0)], &[K(2), COL, S(0)], &[K(3), COL, S(0)], &[K(4), COL, S(0)],
        &[K(5), COL, S(0)], &[K(6), COL, S(0)], &[K(7), COL, S(0)], &[K(8), COL, S(0)], &[K(9), COL, S(0)],
        &[K(10), COL, S(0)], &[K(11), COL, S(0)], &[K(12), COL, S(0)], &[K(13), COL, S(0)], &[K(14), COL, S(0)],
        &[K(15), COL, S(0)], &[K(16), COL, S(0)],
    ]),
    // RectangleComponentConfig: SOLIDCOLOR OUTLINECOLOR
    (EE_WON_CFG_KEYS_RECTANGLECOMPONENTCONFIG_VIRTUAL24_KEY, &[&[COL, S(0)], &[COL, S(1)]]),
    // RectangleComponent3DConfig: SOLIDCOLOR LIGHTCOLOR DARKCOLOR UP THICKNESS
    (EE_WON_CFG_KEYS_RECTANGLECOMPONENT3DCONFIG_VIRTUAL24_KEY, &[&[COL, S(0)], &[COL, S(1)], &[COL, S(2)], &[B, S(3)], &[I, S(4)]]),
    // ImageComponentConfig: IMAGE TILE STRETCH
    (EE_WON_CFG_KEYS_IMAGECOMPONENTCONFIG_VIRTUAL24_KEY, &[&[IMG, S(0)], &[B, S(1)], &[B, S(2)]]),
    // ScreenContainerConfig: ADDSCREEN SHOWSCREEN
    (EE_WON_CFG_KEYS_SCREENCONTAINERCONFIG_VIRTUAL24_KEY, &[&[COMP, S(0)], &[COMP, S(1)]]),
    // MultiListAreaConfig: SORTCOLUMN COLUMNWIDTH NUMCOLUMNS DYNAMICSIZECOLUMN SORTCOLUMNFUNC AUTOGROWCOLUMNS COLUMNHALIGN
    (EE_WON_CFG_KEYS_MULTILISTAREACONFIG_VIRTUAL24_INSTRUCTION, &[
        &[I, C, STR, SORT_TYPE, S(0)], &[I, C, I, S(1)], &[I, S(2)], &[I, S(3)],
        &[I, C, STR, N(EE_WON_CFG_NAMES_MULTILISTAREACONFIG_VIRTUAL24_NAME, &[0], Miss::Throw(b"Unknown sort func: ")), S(4)],
        &[B, S(5)], &[I, C, R(Rd::HorzAlign), S(6)],
    ]),
    // MultiListHeaderConfig: SETCOLUMN MULTILISTAREA
    (EE_WON_CFG_KEYS_MULTILISTHEADERCONFIG_VIRTUAL24_INSTRUCTION, &[&[I, C, COMP, S(0)], &[R(Rd::MultiListArea), S(1)]]),
    // ScrollbarConfig: VERTICAL RESIZETHUMB MINTHUMBSIZE
    (EE_WON_CFG_KEYS_SCROLLBARCONFIG_VIRTUAL24_INSTRUCTION, &[&[B, S(0)], &[B, S(1)], &[I, S(2)]]),
    // TabCtrlConfig: ADDTAB TABBARONRIGHT ARROWSONLEFT TABBARHEIGHT TABOVERLAP TABBAROVERLAP TABVERTOFFSET TABHORZOFFSET
    (EE_WON_CFG_KEYS_TABCTRLCONFIG_VIRTUAL24_KEY, &[
        &[R(Rd::Button), C, R(Rd::Container), S(0)], &[B, S(1)], &[B, S(2)], &[I, S(3)], &[I, S(4)], &[I, S(5)],
        &[I, S(6)], &[I, S(7)],
    ]),
    // BrowserComponentConfig: TRANSPARENT (no argument) SCROLLER FONTSIZE
    (EE_WON_CFG_KEYS_BROWSERCOMPONENTCONFIG_VIRTUAL24_INSTRUCTION, &[
        &[S(0)], &[R(Rd::Scroller), S(1)],
        &[STR, N(EE_WON_CFG_NAMES_BROWSERCOMPONENTCONFIG_VIRTUAL24_VALUE, &[0, 1, 2, 3, 4], Miss::Throw(b"Invalid font size: ")), S(2)],
    ]),
    // ComboBoxConfig: LISTBOXWIDTH LISTBOXHEIGHT LISTBOXSIZE (no comma) TEXT TEXTITEM SELITEM NOTYPE MAXCHARS SHOWBUTTONWHENDISABLED
    (EE_WON_CFG_KEYS_COMBOBOXCONFIG_VIRTUAL24_KEY, &[
        &[I, S(0)], &[I, S(1)], &[I, I, S(2)], &[STR, S(3)], &items(4), &[I, S(5)], &[B, S(6)], &[I, S(7)], &[B, S(8)],
    ]),
    // DialogConfig: ALLOWDRAG KEEPINROOT ENDONESCAPE DONTENDONESCAPE DEFAULTBUTTON
    (EE_WON_CFG_KEYS_DIALOGCONFIG_VIRTUAL24_INSTRUCTION, &[&[B, S(0)], &[B, S(1)], &[I, S(2)], &[S(3)], &[R(Rd::Button), S(4)]]),
    // ImageButtonConfig: NORMALIMAGE OVERIMAGE DOWNIMAGE DISABLEDIMAGE CHECKEDIMAGE
    (EE_WON_CFG_KEYS_IMAGEBUTTONCONFIG_VIRTUAL24_INSTRUCTION, &[
        &[K(0), IMG, S(0)], &[K(1), IMG, S(0)], &[K(2), IMG, S(0)], &[K(3), IMG, S(0)], &[K(4), IMG, S(0)],
    ]),
    // LabelConfig: TEXT FONT TEXTCOLOR BACKGROUND VERTALIGN HORZALIGN WRAP ADJUSTHEIGHTTOFITTEXT
    (EE_WON_CFG_KEYS_LABELCONFIG_VIRTUAL24_INSTRUCTION, &[
        &[STR, S(0)], &[R(Rd::Font), S(1)], &[COL, S(2)], &[R(Rd::Background), S(3)], &[R(Rd::VertAlign), S(4)],
        &[R(Rd::HorzAlign), S(5)], &[B, S(6)], &[B, S(7)],
    ]),
    // ListAreaConfig: LISTFLAGS TEXTITEM FONT TEXTCOLOR SELCOLOR LISTSORTTYPE
    (EE_WON_CFG_KEYS_LISTAREACONFIG_VIRTUAL24_ININSTRUCTION, &[
        &flags(EE_WON_CFG_NAMES_LISTAREACONFIG_READLISTFLAGS_NAME, LIST_FLAGS, b"Unknown list flag: ", 0),
        &items(1), &[R(Rd::Font), S(2)], &[COL, S(3)], &[R(Rd::SelColor), S(4)], &[STR, SORT_TYPE, S(5)],
    ]),
    // InputBoxConfig: TEXT PASSWORDCHAR ALLOWSELECTION MAXCHARS CHARWIDTH BACKGROUND DISABLEDBACKGROUND ICON TEXTCOLOR
    // DISABLEDTEXTCOLOR SELCOLOR SELONFOCUS MAXINPUTHISTORY USEDISABLEDCOLORS CURSORBLINKRATE (on[,off])
    (EE_WON_CFG_KEYS_INPUTBOXCONFIG_VIRTUAL24_ININSTRUCTION, &[
        &[STR, S(0)], &[R(Rd::Char), S(1)], &[B, S(2)], &[I, S(3)], &[I, S(4)], &[R(Rd::Background), S(5)],
        &[R(Rd::Background), S(6)], &[IMG, S(7)], &[COL, S(8)], &[COL, S(9)], &[R(Rd::SelColor), S(10)], &[B, S(11)],
        &[I, S(12)], &[B, S(13)], &[I, Je(4), C, I, S(14)],
    ]),
    // TextAreaConfig: TEXTFLAGS TEXT FORMATTEDTEXT FONT TEXTCOLOR SELCOLOR LINKFONT MAXCHARS MAXLINES WRAPINDENTSIZE HORZALIGN
    (EE_WON_CFG_KEYS_TEXTAREACONFIG_VIRTUAL24_KEY, &[
        &flags(EE_WON_CFG_NAMES_TEXTAREACONFIG_VIRTUAL24_FLAG, &[1, 2, 4, 8, 0x10, 0x20], b"Unknown text flag: ", 0),
        &[STR, S(1)], &[STR, S(2)], &[R(Rd::Font), S(3)], &[COL, S(4)], &[R(Rd::SelColor), S(5)], &[R(Rd::Font), S(6)],
        &[I, S(7)], &[I, S(8)], &[I, S(9)], &[R(Rd::HorzAlign), S(10)],
    ]),
    // TreeAreaConfig: LISTSORTTYPE
    (EE_WON_CFG_KEYS_TREEAREACONFIG_VIRTUAL24_INSTRUCTION, &[&[STR, SORT_TYPE, S(0)]]),
    // WONSimpleButtonConfig: SCALEIMAGE TYPE BUTTONSTATE BUTTONSTATES (up to four images) CHECKMOUSEBUTTONDOWN
    (EE_WON_CFG_KEYS_WONSIMPLEBUTTONCONFIG_VIRTUAL24_THEINSTRUCTION, &[
        &[B, S(0)], &[STR, S(1)],
        &[STR, C, N(EE_WON_CFG_NAMES_WONSIMPLEBUTTONCONFIG_HANDLEBUTTONSTATE_ASTATESTR, &[0, 1, 2, 3], Miss::Throw(b"Invalid button state: ")), IMG, S(2)],
        &[X, K(0), IMG, S(2), Je(END), C, X, K(1), IMG, S(2), Je(END), C,
          X, K(2), IMG, S(2), Je(END), C, X, K(3), IMG, S(2), Je(END), C],
        &[B, S(3)],
    ]),
    // WONButtonConfig: FONT TYPE TEXTCOLOR DEFAULTTEXTCOLOR VERTALIGN HORZALIGN TRANSPARENT ADJUSTHEIGHTTOFITTEXT WRAP
    // DRAWGRAYTEXT TEXTPADDING FOCUSPADDING HORZTEXTPAD (left[,right]) INCREMENTHORZTEXTPAD and INCREMENTVERTTEXTPAD
    // (accepted, ignored) BUTTONSTATE (state, image[, colour[, font]]) SCALEIMAGE FOCUSSTYLE
    (EE_WON_CFG_KEYS_WONBUTTONCONFIG_VIRTUAL24_THEINSTRUCTION, &[
        &[R(Rd::Font), S(0)], &[STR, S(1)], &[COL, S(2)], &[COL, S(3)], &[R(Rd::VertAlign), S(4)], &[R(Rd::HorzAlign), S(5)],
        &[B, S(6)], &[B, S(7)], &[B, S(8)], &[B, S(9)], &[I, C, I, C, I, C, I, S(10)], &[I, C, I, C, I, C, I, S(11)],
        &[I, Je(4), C, I, S(12)], &[], &[],
        // the state's value: the state, and 0x100 for the checked states
        &[STR, C, N(EE_WON_CFG_NAMES_WONBUTTONCONFIG_HANDLESETBUTTONSTATE_ASTATESTR,
                    &[0, 1, 2, 3, 4, 0x100, 0x101, 0x102, 0x103, 0x104], Miss::Throw(b"Invalid button state: ")),
          IMG, Je(10), C, COL, Je(10), C, R(Rd::Font), S(15)],
        &[B, S(16)], &[B, S(17)],
    ]),
    // SplitterConfig: ADDQUADRANT ADDSPLITTER ADDINVISIBLESPLITTER (type[,size]) ADDCOMPLEXSPLITTER (container,type[,drag])
    // MINLEFTRIGHT MINTOPBOTTOM SPLITTERPERCENTAGES MAXQUADRANT UNMAXQUADRAN SPLITTERPOS REGISTERMAXBUTTON
    (EE_WON_CFG_KEYS_SPLITTERCONFIG_VIRTUAL24_THEINSTRUCTION, &[
        &[COMP, C, STR, QUADRANT, S(0)], &[COMP, C, STR, SPLITTER, S(1)], &[STR, SPLITTER, Je(5), C, I, S(2)],
        &[R(Rd::Container), C, STR, SPLITTER, Je(7), C, COMP, S(3)], &[I, C, I, S(4)], &[I, C, I, S(5)], &[I, C, I, S(6)],
        &[STR, QUADRANT, S(7)], &[S(8)], &[I, C, I, S(9)], &[R(Rd::Button), C, STR, QUADRANT, S(10)],
    ]),
    // WONScrollbarConfig: TRANSPARENT
    (EE_WON_CFG_KEYS_WONSCROLLBARCONFIG_VIRTUAL24_KEY, &[&[B, S(0)]]),
    // WONHeaderControlConfig: SETSTANDARDCOLUMN (after the list header config's keys)
    (EE_WON_CFG_KEYS_WONHEADERCONTROLCONFIG_VIRTUAL24_KEY, &[&[I, C, STR, S(0)]]),
    // WONListCtrlConfig: HEADERHEIGHT NUMCOLUMNS DYNAMICSIZECOLUMN LISTFLAGS SETSTANDARDCOLUMN SETCOLUMN
    (EE_WON_CFG_KEYS_WONLISTCTRLCONFIG_VIRTUAL24_KEY, &[
        &[I, S(0)], &[I, S(1)], &[I, S(2)], &flags(EE_WON_CFG_NAMES_LISTAREACONFIG_READLISTFLAGS_NAME, LIST_FLAGS, b"Unknown list flag: ", 3),
        &[I, C, STR, C, I, S(4)], &[I, C, COMP, C, I, S(5)],
    ]),
    // WONFrameComponentConfig: BORDERS (each set as read) IMAGE
    (EE_WON_CFG_KEYS_WONFRAMECOMPONENTCONFIG_VIRTUAL24_KEY, &[&[I, S(0), C, I, S(1), C, I, S(2), C, I, S(3)], &[IMG, S(4)]]),
    // WONComboBoxConfig: DRAWFRAME BUTTONINFRAME FRAME
    (EE_WON_CFG_KEYS_WONCOMBOBOXCONFIG_VIRTUAL24_KEY, &[&[B, S(0)], &[B, S(1)], &[R(Rd::Frame), S(2)]]),
    // WONTabCtrlConfig: TRANSPARENT ADDSTANDARDTAB FRAME
    (EE_WON_CFG_KEYS_WONTABCTRLCONFIG_VIRTUAL24_KEY, &[&[B, S(0)], &[STR, C, R(Rd::Container), S(1)], &[R(Rd::Frame), S(2)]]),
    // WONScrollContainerConfig: DRAWFRAME TRANSPARENT FRAME CORNER
    (EE_WON_CFG_KEYS_WONSCROLLCONTAINERCONFIG_VIRTUAL24_KEY, &[&[B, S(0)], &[B, S(1)], &[R(Rd::Frame), S(2)], &[IMG, S(3)]]),
    // ScrollAreaConfig: BACKGROUND BORDERPADDING
    (EE_WON_CFG_KEYS_SCROLLAREACONFIG_VIRTUAL24_INSTRUCTION, &[&[R(Rd::Background), S(0)], &[I, C, I, C, I, C, I, S(1)]]),
    // ScrollerConfig: SCROLLAREA
    (EE_WON_CFG_KEYS_SCROLLERCONFIG_VIRTUAL24_INSTRUCTION, &[&[R(Rd::ScrollArea), S(0)]]),
    // ScrollbarScrollerConfig: SCROLLBARCONDITIONS (horizontal, vertical)
    (EE_WON_CFG_KEYS_SCROLLBARSCROLLERCONFIG_VIRTUAL24_INSTRUCTION, &[&[STR, CONDITION, C, STR, CONDITION, S(0)]]),
    // ComponentConfig::Virtual24 (MODIFY and MAPCOMPONENT answer through their C++ handlers: no program): CONTROLID
    // LEFT TOP WIDTH HEIGHT (the set-size flags before the read) POS SIZE TRANSLUCENTCOLOR (colour[,level 4])
    // SIZEATLEAST SETDESIREDSIZE SETDESIREDWIDTH SETDESIREDHEIGHT POSSIZE ENABLE SETVISIBLE REQUESTFOCUS DEFAULTCURSOR
    // COMPONENTFLAGS DECODEIMAGES SHOWPARSETIME STARTPARSETIMER STOPPARSETIMER; setters 30-33: the width, height and
    // both set flags, SetDesiredSizeIfNecessary
    (EE_WON_CFG_KEYS_COMPONENTCONFIG_VIRTUAL24_KEY, &[
        &[], &[], &[I, S(2)], &[I, S(3)], &[I, S(4)], &[S(30), I, S(5)], &[S(31), I, S(6)], &[I, C, I, S(7)],
        &[S(32), I, C, I, S(8)], &[COL, Je(4), C, I, S(9)], &[S(33), I, C, I, S(10)], &[I, C, I, S(11)], &[I, S(12)],
        &[I, S(13)], &[S(32), I, C, I, C, I, C, I, S(14)], &[B, S(15)], &[B, S(16)], &[B, S(17)], &[R(Rd::Cursor), S(18)],
        &flags(EE_WON_CFG_NAMES_COMPONENTCONFIG_VIRTUAL24_NAME, COMPONENT_FLAGS, b"Unknown component flag: ", 19),
        &[B, S(20)], &[B, S(21)], &[S(22)], &[S(23)],
    ]),
    // WONSkinConfig: WINSKIN (ignored) ADDBUTTONTYPE ADDSIMPLEBUTTONTYPE and the template controls (the typed check
    // in the setter, right after the read), SETARROWBUTTON (direction), the scroll pieces (Vert or another word),
    // BUTTONCLICKSOUND (its C++ reads), SETCURSOR (standard cursor, image)
    (EE_WON_CFG_KEYS_WONSKINCONFIG_VIRTUAL24_THEINSTRUCTION, &[
        &[], &[STR, C, COMP, S(1)], &[STR, C, COMP, S(2)], &[COMP, S(3)], &[COMP, S(4)], &[COMP, S(5)], &[COMP, S(6)],
        &[COMP, S(7)], &[R(Rd::Direction), C, COMP, S(8)], &[COMP, S(9)], &[COMP, S(10)], &[STR, VERT, C, COMP, S(11)],
        &[STR, VERT, C, COMP, S(12)], &[STR, VERT, C, COMP, S(13)], &[COMP, S(14)], &[COMP, S(15)], &[COMP, S(16)],
        &[COMP, S(17)], &[COMP, S(18)], &[COMP, S(19)], &[S(20)], &[R(Rd::StdCursor), C, IMG, S(21)],
    ]),
    // FontConfig: SRC SIZE (the recalculation flag first) STYLE (the flag set at each turn, the empty flag's too; Bold
    // Italic Plain Underline added or removed) SETDEFAULTFONT SETNAMEDFONT; setter 5: the recalculation flag
    (EE_WON_CFG_KEYS_FONTCONFIG_VIRTUAL24_INSTRUCTION, &[
        &[R(Rd::Font), S(0)], &[S(5), I, S(1)],
        &[S(5), X, R(Rd::Flag), Jz(END), N(EE_WON_CFG_NAMES_FONTCONFIG_VIRTUAL24_FLAG, &[1, 2, 0, 4], Miss::Throw(b"Unknown font style: ")), S(2), J(0)],
        &[R(Rd::Font), S(3)], &[STR, C, R(Rd::Font), S(4)],
    ]),
    // ContainerConfig (R6 WON round 40): ADD (a component list) ADDLAYOUTPOINT (a layout point list) NEWLAYOUTPOINT and
    // LAYOUT (their C++ handlers) LAYOUTID ENABLELAYOUT (on, then a list of ids) RELAYOUT LAYOUTCHAIN LAYOUTREPEAT (C++),
    // the same-size (both, width, height) and centre (both, horizontal, vertical) layouts, the space-evenly layouts
    // (horizontal, vertical), the clear-right layout (component, pad, a list), NOOVERLAPLAYOUT (C++), the size-at-least
    // layout (target, two pads, `, component` pairs; under the default id), ISOLATETABFOCUS ONLYCHILDINPUT
    (EE_WON_CFG_KEYS_CONTAINERCONFIG_VIRTUAL24_THEINSTRUCTION, &[
        &[COMP, S(0), Je(END), C, J(0)], &[R(Rd::LayoutPoint), S(1), Je(END), C, J(0)], &[STR, S(2), Je(END), C, J(0)],
        &[F(0)], &[I, S(4)], &[B, C, I, S(5), Je(END), J(1)], &[S(6)], &[F(1)], &[F(2)],
        &same(9), &same(10), &same(11), &center(12), &center(13), &center(14), &space(15), &space(16),
        &[COMP, C, I, C, S(17), COMP, S(20), Je(10), C, J(5), S(21)], &[F(3)],
        &[COMP, C, I, C, I, S(19), Je(11), C, COMP, S(20), J(6), S(22)], &[B, S(23)], &[B, S(24)],
    ]),
    // ImageConfig: SRC SIZE
    (EE_WON_CFG_KEYS_IMAGECONFIG_VIRTUAL24_ININSTRUCTION, &[&[IMG, S(0)], &[I, C, I, S(1)]]),
    // StretchImageConfig: SRC TILE BORDERS SKIPCENTER MULTIEXPORT MULTICROPEXPORT EXPORT (round 41)
    (EE_WON_CFG_KEYS_STRETCHIMAGECONFIG_VIRTUAL24_INSTRUCTION, &[
        &[R(Rd::RawImage), S(0)], &[B, C, B, S(1)], &[I, C, I, C, I, C, I, S(2), Je(END), C, B, C, B, S(1)], &[B, S(3)],
        &[F(4)], &[F(5)], &[STR, C, S(8), R(Rd::RawImage), S(7)],
    ]),
    // ImageFilterConfig: SRC FILTER DUPLICATE MULTIHORZCROP EXPORT (round 41)
    (EE_WON_CFG_KEYS_IMAGEFILTERCONFIG_VIRTUAL24_ININSTRUCTION, &[&[R(Rd::RawImage), S(0)], &[F(6)], &[S(2)], &[F(8)], &[F(7)]]),
    // StretchCenterImageConfig: STRETCHIMAGE CENTERIMAGE
    (EE_WON_CFG_KEYS_STRETCHCENTERIMAGECONFIG_VIRTUAL24_INSTRUCTION, &[&[IMG, S(0)], &[IMG, S(1)]]),
];

// ---- the handlers written out (R6 WON round 41): ContainerConfig's LAYOUT family and NOOVERLAPLAYOUT, whose
// reads depend on the config's state (the previous rule's reference, instructions and offsets) and on the words
// read. The state stays the config's (mLayoutRef, mLayoutInstruction, mLayoutParams): setter 25 puts the
// instructions and offsets in the frame, 26 the reference (throwing "Invalid LayoutChain" when there is none), 27
// keeps the offsets read so far (a read that throws leaves the earlier ones set, as the original's assignments
// did), 28 adds the rule (Container::Fn2F6140) and keeps it as the config's state, 29 makes the no-overlap layout.

type Native = fn(i32, &mut dyn CfgHost) -> bool;
static NATIVE: [Native; 9] = [
    |t, h| layout(t, h, false, false),
    |t, h| layout(t, h, true, false),
    |t, h| layout(t, h, false, true),
    no_overlap,
    crate::cfgimg::stretch_multi_export,
    crate::cfgimg::stretch_multi_crop,
    crate::cfgimg::filter_key,
    crate::cfgimg::filter_export,
    crate::cfgimg::filter_multi_crop,
];

/// The LAYOUT keywords (guilayout's), NUL-terminated.
const LAYOUT_NAMES: [&[u8]; 15] = [
    b"SameWidth\0",
    b"SameHeight\0",
    b"Above\0",
    b"Below\0",
    b"Right\0",
    b"Left\0",
    b"SameLeft\0",
    b"SameRight\0",
    b"SameTop\0",
    b"SameBottom\0",
    b"GrowToRight\0",
    b"GrowToLeft\0",
    b"GrowToTop\0",
    b"GrowToBottom\0",
    b"SameSize\0",
];

/// `ContainerConfig::HandleLayout(chain, repeat)`: the target, the instruction words (or the previous rule's), the
/// reference (or the previous rule's), up to four offsets (the ones not read zeroed, or kept from the previous
/// rule by a chain or repeat that read none); the rule added and kept.
fn layout(table: i32, h: &mut dyn CfgHost, chain: bool, repeat: bool) -> bool {
    let set = |n: i32| table << 8 | n;
    h.clear();
    if !h.apply(set(25)) {
        return false;
    }
    let prev = h.int(0);
    let mut params = [h.int(1), h.int(2), h.int(3), h.int(4)];
    h.clear();
    if !h.read(Rd::Comp) {
        return false;
    }
    let mut instructions = 0;
    if !chain && !repeat {
        if !h.comma() {
            return false;
        }
        loop {
            if !h.read(Rd::Word) {
                return false;
            }
            if h.empty(0) {
                break;
            }
            let k = h.keyword(0, &LAYOUT_NAMES);
            if k < 0 {
                h.fail(b"Unknown layout instruction: ", 0);
                return false;
            }
            instructions |= crate::guilayout::LAYOUT_KEYWORDS[k as usize].1;
        }
    } else {
        instructions = prev;
    }
    if chain || (repeat && h.end()) {
        if !h.apply(set(26)) {
            return false;
        }
    } else if !h.comma() || !h.read(Rd::Comp) {
        return false;
    }
    if !h.end() && !h.comma() {
        return false;
    }
    // the offsets, each read into the frame's ints in turn; a throw keeps the ones read
    let keep = |h: &mut dyn CfgHost, p: &[i32; 4]| {
        p.iter().for_each(|&v| h.push(v));
        h.apply(set(27));
    };
    let mut read = 0usize;
    while read < 4 {
        if h.end() {
            break;
        }
        if !h.read(Rd::Int) {
            keep(h, &params);
            return false;
        }
        params[read] = h.int(read as i32);
        read += 1;
        if !h.end() && !h.comma() {
            keep(h, &params);
            return false;
        }
    }
    if crate::guilayout::layout_zero_rest(chain, repeat, read as i32) {
        params[read..].fill(0);
    }
    h.push(instructions);
    params.iter().for_each(|&v| h.push(v));
    h.push(i32::from(repeat));
    h.apply(set(28))
}

/// `ContainerConfig::HandleNoOverlapLayout`: the target, the side words, the reference and two paddings, then more
/// components; the layout added under the default layout id.
fn no_overlap(table: i32, h: &mut dyn CfgHost) -> bool {
    let set = |n: i32| table << 8 | n;
    h.clear();
    if !h.read(Rd::Comp) || !h.comma() {
        return false;
    }
    let mut instructions = 0;
    loop {
        if !h.read(Rd::Word) {
            return false;
        }
        if h.empty(0) {
            break;
        }
        match h.name(EE_WON_CFG_NAMES_CONTAINERCONFIG_HANDLENOOVERLAPLAYOUT_ASTR, 0) {
            k @ 0..=3 => instructions |= 0x100 << k,
            _ => {
                h.fail(b"Unknown no overlap instruction: ", 0);
                return false;
            }
        }
    }
    if !h.comma() || !h.read(Rd::Comp) || !h.comma() || !h.read(Rd::Int) || !h.comma() || !h.read(Rd::Int) {
        return false;
    }
    h.push(instructions);
    if !h.apply(set(29)) {
        return false;
    }
    while !h.end() {
        if !h.comma() || !h.read(Rd::Comp) || !h.apply(set(20)) {
            return false;
        }
    }
    h.apply(set(22))
}

/// The program of `key` in the handler of `table`; None for a key the handler does not hold (or no handler).
pub fn program(table: i32, key: &[u8]) -> Option<&'static [Op]> {
    let (_, progs) = PROGRAMS.iter().find(|(t, _)| *t == table)?;
    let i = key_index(table, key);
    if i < 0 {
        return None;
    }
    progs.get(i as usize).copied()
}

/// What the interpreter asks of its host (the C++ host, or the tests').
pub trait CfgHost {
    fn read(&mut self, kind: EeWonCfgRead) -> bool;
    fn comma(&mut self) -> bool;
    fn end(&mut self) -> bool;
    /// The name index of the frame's string `slot` in the name table `t`.
    fn name(&mut self, t: i32, slot: i32) -> i32;
    fn empty(&mut self, slot: i32) -> bool;
    fn push(&mut self, v: i32);
    fn apply(&mut self, setter: i32) -> bool;
    fn fail(&mut self, msg: &[u8], slot: i32);
    fn clear(&mut self);
    /// The frame's int `slot`.
    fn int(&mut self, slot: i32) -> i32;
    /// The index of the frame's string `slot` among `names` (NUL-terminated ASCII), compared as
    /// `GUIString::CompareNoCase` compares with narrow text; -1 for none.
    fn keyword(&mut self, slot: i32, names: &[&[u8]]) -> i32;
}

/// Runs a program: true when it ran to its end, false when a read, a comma, a setter or a name threw (the host
/// holds the exception).
pub fn run(table: i32, prog: &[Op], h: &mut impl CfgHost) -> bool {
    let mut pc = 0usize;
    // the frame's strings so far (the name reads take the last one)
    let mut strings = 0i32;
    h.clear();
    while pc < prog.len() {
        let mut next = pc + 1;
        match prog[pc] {
            R(k) => {
                if !h.read(k) {
                    return false;
                }
                if matches!(k, Rd::Str | Rd::Flag) {
                    strings += 1;
                }
            }
            C => {
                if !h.comma() {
                    return false;
                }
            }
            S(n) => {
                if !h.apply(table << 8 | i32::from(n)) {
                    return false;
                }
            }
            K(v) => h.push(v),
            N(t, values, miss) => {
                let i = h.name(t, strings - 1);
                match values.get(i as usize).filter(|_| i >= 0) {
                    Some(v) => h.push(*v),
                    None => match miss {
                        Miss::Throw(m) => {
                            h.fail(m, strings - 1);
                            return false;
                        }
                        Miss::Bare(m) => {
                            h.fail(m, -1);
                            return false;
                        }
                        Miss::Skip => return true,
                        Miss::Value(v) => h.push(v),
                    },
                }
            }
            Je(t) => {
                if h.end() {
                    next = usize::from(t);
                }
            }
            J(t) => next = usize::from(t),
            Jz(t) => {
                if h.empty(strings - 1) {
                    next = usize::from(t);
                }
            }
            X => {
                h.clear();
                strings = 0;
            }
            F(n) => return NATIVE[usize::from(n)](table, h),
        }
        pc = next;
    }
    true
}

struct Ffi<'a>(&'a EeWonCfgTabHost);

/// Runs a program over a host (the game's frame, cfgtabgame.rs).
pub(crate) fn run_host(table: i32, prog: &[Op], host: &EeWonCfgTabHost) -> bool {
    run(table, prog, &mut Ffi(host))
}

impl Ffi<'_> {
    fn units(&mut self, slot: i32) -> (*const c_void, u16, u32) {
        let (mut len, mut unit) = (0u16, 0u32);
        let p = (self.0.text)(self.0.ctx, slot, &mut len, &mut unit);
        (p, len, unit)
    }
}

impl Ffi<'_> {
    /// A read's, a comma's failure: its message the host's exception; a host op's exception is in `cc_frame`.
    fn done(&mut self, r: Result<(), crate::compcfg::CcErr>) -> bool {
        match r {
            Ok(()) => true,
            Err(crate::compcfg::CcErr::Msg(m)) => {
                self.fail(&m, -1);
                false
            }
            Err(crate::compcfg::CcErr::Host) => false,
        }
    }
}

impl CfgHost for Ffi<'_> {
    fn read(&mut self, kind: EeWonCfgRead) -> bool {
        let h = self.0;
        if let (false, Some(put)) = (h.cc.is_null(), h.put) {
            let mut push = |v: i32| (h.push)(h.ctx, v);
            let mut put = |k: EeWonCfgRead, v: isize| put(h.ctx, k, v);
            if let Some(r) = crate::compcfg::tab_read(h.cc, h.cc_frame, kind, &mut push, &mut put) {
                return self.done(r);
            }
        }
        (h.read)(h.ctx, kind)
    }
    fn comma(&mut self) -> bool {
        if !self.0.cc.is_null() {
            let r = crate::compcfg::tab_comma(self.0.cc);
            return self.done(r);
        }
        self.0.comma.is_some_and(|f| f(self.0.ctx))
    }
    fn end(&mut self) -> bool {
        if !self.0.cc.is_null() {
            return crate::compcfg::tab_end(self.0.cc);
        }
        self.0.end.is_some_and(|f| f(self.0.ctx))
    }
    fn name(&mut self, t: i32, slot: i32) -> i32 {
        let (p, len, unit) = self.units(slot);
        // SAFETY: the host's units of the string (its contract)
        unsafe { ee_won_gui_cfg_name(t, p, len, unit) }
    }
    fn empty(&mut self, slot: i32) -> bool {
        self.units(slot).1 == 0
    }
    fn push(&mut self, v: i32) {
        (self.0.push)(self.0.ctx, v)
    }
    fn apply(&mut self, setter: i32) -> bool {
        // a setter that calls a widget's Rust object is made here (cfgset.rs); the rest are the host's
        // (and in the game the setters on the component's members and Rust objects, cfggame.rs: R6 WON GUI round 48)
        crate::cfgset::apply(self.0, setter)
            || crate::cfggame::set(self.0, setter)
            || (self.0.apply)(self.0.ctx, setter)
    }
    fn fail(&mut self, msg: &[u8], slot: i32) {
        (self.0.fail)(self.0.ctx, msg.as_ptr(), msg.len(), slot)
    }
    fn clear(&mut self) {
        (self.0.clear)(self.0.ctx)
    }
    fn int(&mut self, slot: i32) -> i32 {
        (self.0.peek)(self.0.ctx, slot)
    }
    fn keyword(&mut self, slot: i32, names: &[&[u8]]) -> i32 {
        let (p, len, unit) = self.units(slot);
        // SAFETY: the host's units of the string (its contract); the names end in NUL
        let hit = |n: &&[u8]| unsafe {
            crate::guistring::ee_won_guistring_compare_narrow(p, len, 0, n.as_ptr(), true, unit) == 0
        };
        names.iter().position(hit).map_or(-1, |i| i as i32)
    }
}

/// Whether `table` is one of the reader's handlers, for tests.
#[cfg(test)]
pub(crate) fn ee_won_cfg_tab_has(table: i32) -> bool {
    PROGRAMS.iter().any(|(t, _)| *t == table)
}

// ---- the setter tables' keys under the short names WONCfgTable.inl's setter numbers use (`EE_CFG_KEY(BUTTON, 1)`;
// R6 WON GUI round 35: the C++ alias enum)
pub const EE_WON_CFG_T_BUTTON: i32 = EE_WON_CFG_KEYS_BUTTONCONFIG_VIRTUAL24_ININSTRUCTION;
pub const EE_WON_CFG_T_MSBUTTON: i32 = EE_WON_CFG_KEYS_MSBUTTONCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_PERCENT: i32 = EE_WON_CFG_KEYS_PERCENTLAYOUTCONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_SCHEME: i32 = EE_WON_CFG_KEYS_COLORSCHEMECONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_RECT: i32 = EE_WON_CFG_KEYS_RECTANGLECOMPONENTCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_RECT3D: i32 = EE_WON_CFG_KEYS_RECTANGLECOMPONENT3DCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_IMAGECOMP: i32 = EE_WON_CFG_KEYS_IMAGECOMPONENTCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_SCREEN: i32 = EE_WON_CFG_KEYS_SCREENCONTAINERCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_MULTILIST: i32 = EE_WON_CFG_KEYS_MULTILISTAREACONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_BROWSER: i32 = EE_WON_CFG_KEYS_BROWSERCOMPONENTCONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_COMBO: i32 = EE_WON_CFG_KEYS_COMBOBOXCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_DIALOG: i32 = EE_WON_CFG_KEYS_DIALOGCONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_IMAGEBUTTON: i32 = EE_WON_CFG_KEYS_IMAGEBUTTONCONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_LABEL: i32 = EE_WON_CFG_KEYS_LABELCONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_LISTAREA: i32 = EE_WON_CFG_KEYS_LISTAREACONFIG_VIRTUAL24_ININSTRUCTION;
pub const EE_WON_CFG_T_INPUT: i32 = EE_WON_CFG_KEYS_INPUTBOXCONFIG_VIRTUAL24_ININSTRUCTION;
pub const EE_WON_CFG_T_TEXTAREA: i32 = EE_WON_CFG_KEYS_TEXTAREACONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_SIMPLE: i32 = EE_WON_CFG_KEYS_WONSIMPLEBUTTONCONFIG_VIRTUAL24_THEINSTRUCTION;
pub const EE_WON_CFG_T_WONBUTTON: i32 = EE_WON_CFG_KEYS_WONBUTTONCONFIG_VIRTUAL24_THEINSTRUCTION;
pub const EE_WON_CFG_T_WSCROLLBAR: i32 = EE_WON_CFG_KEYS_WONSCROLLBARCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_WLISTCTRL: i32 = EE_WON_CFG_KEYS_WONLISTCTRLCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_WCOMBO: i32 = EE_WON_CFG_KEYS_WONCOMBOBOXCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_WTABCTRL: i32 = EE_WON_CFG_KEYS_WONTABCTRLCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_WSCROLLCONT: i32 = EE_WON_CFG_KEYS_WONSCROLLCONTAINERCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_SCROLLAREA: i32 = EE_WON_CFG_KEYS_SCROLLAREACONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_STRETCHCENTER: i32 = EE_WON_CFG_KEYS_STRETCHCENTERIMAGECONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_COMPONENT: i32 = EE_WON_CFG_KEYS_COMPONENTCONFIG_VIRTUAL24_KEY;
pub const EE_WON_CFG_T_SKIN: i32 = EE_WON_CFG_KEYS_WONSKINCONFIG_VIRTUAL24_THEINSTRUCTION;
pub const EE_WON_CFG_T_FONT: i32 = EE_WON_CFG_KEYS_FONTCONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_IMAGE: i32 = EE_WON_CFG_KEYS_IMAGECONFIG_VIRTUAL24_ININSTRUCTION;
pub const EE_WON_CFG_T_CONTAINER: i32 = EE_WON_CFG_KEYS_CONTAINERCONFIG_VIRTUAL24_THEINSTRUCTION;
pub const EE_WON_CFG_T_STRETCHIMAGE: i32 = EE_WON_CFG_KEYS_STRETCHIMAGECONFIG_VIRTUAL24_INSTRUCTION;
pub const EE_WON_CFG_T_IMAGEFILTER: i32 = EE_WON_CFG_KEYS_IMAGEFILTERCONFIG_VIRTUAL24_ININSTRUCTION;

#[cfg(test)]
#[path = "cfgtab_tests.rs"]
mod tests;
