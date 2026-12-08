//! Pure safe Rust layout geometry for the `iced` WON Lobby (`lan_lobby`, `won_staging`, `won_internet`).
//!
//! No `.cfg` files are parsed at runtime — all `1024x768` design-space rectangles and 9-slice
//! border widths are defined directly in Rust.

use iced_core::Color;

/// 9-slice border widths `(left, top, right, bottom)` plus edge tiling flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WonBorders {
    pub edges: [u32; 4],
    pub tile_horz: bool,
    pub tile_vert: bool,
}

/// Skin 9-slice borders and palette colors for the WON Lobby chrome.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct WonSkinMetrics {
    pub push_button_borders: WonBorders,
    pub tab_button_borders: WonBorders,
    pub header_button_borders: WonBorders,
    pub tab_frame_borders: WonBorders,
    pub combo_button_borders: WonBorders,
    pub dialog_back_borders: WonBorders,
    pub dialog_view_area: [f32; 4],
    pub tab_bar_overlap: f32,
    pub tab_horz_offset: f32,
    pub text_normal: Color,
    pub text_active: Color,
    pub text_disabled: Color,
    pub hilight_bg: Color,
    pub border_face: Color,
    pub border_light: Color,
    pub border_shadow: Color,
    pub border_dark: Color,
}

/// `1024x768` rectangles for the shared WON root chrome.
#[derive(Clone, Debug, PartialEq)]
pub struct RootChromeLayout {
    pub tab_frame: [f32; 4],
    pub tab_bg: [f32; 4],
    pub top_tab_x: [[f32; 2]; 5],
    pub top_tab_inactive_x: [[f32; 2]; 5],
    pub top_tab_active_y: [f32; 2],
    pub top_tab_inactive_y: [f32; 2],
    pub game_logo: [f32; 4],
    pub sierra_logo: [f32; 4],
    pub lower_banner_frame: [f32; 4],
    pub lower_banner: [f32; 4],
    pub lower_divider: [f32; 4],
    pub back_button: [f32; 4],
}

/// `1024x768` rectangles for the LAN server list and dialogs.
#[derive(Clone, Debug, PartialEq)]
pub struct LanLobbyLayout {
    pub list_frame: [f32; 4],
    pub list_header: [f32; 4],
    pub list_body: [f32; 4],
    pub list_summary: [f32; 4],
    pub player_name: [f32; 4],
    pub btn_join: [f32; 4],
    pub btn_host: [f32; 4],
    pub btn_refresh: [f32; 4],
    pub col_icon_w: f32,
    pub col_skill_w: f32,
    pub col_address_w: f32,
    pub col_players_w: f32,
    pub col_ping_w: f32,
    pub create_modal: [f32; 4],
    pub password_modal: [f32; 4],
}

/// `1024x768` rectangles for the Staging Room.
#[derive(Clone, Debug, PartialEq)]
pub struct StagingLayout {
    pub game_label: [f32; 4],
    pub chat_log: [f32; 4],
    pub chat_input_box: [f32; 4],
    pub chat_input: [f32; 4],
    pub chat_send: [f32; 4],
    pub start_btn: [f32; 4],
    pub leave_btn: [f32; 4],
    pub user_list: [f32; 4],
    pub kick_btn: [f32; 4],
    pub bottom_tab_0: [f32; 4],
    pub bottom_tab_1: [f32; 4],
    pub bottom_frame: [f32; 4],
    pub options_col1_x: f32,
    pub options_col2_x: f32,
    pub options_col3_x: f32,
    pub options_y0: f32,
    pub options_row_step: f32,
    pub options_check_y0: f32,
    pub options_check_step: f32,
    pub player_name_w: f32,
    pub player_header_y: f32,
    pub player_row_y0: f32,
    pub player_row_step: f32,
    pub citizen_values: Vec<u8>,
}

/// Dialog frame padding and layout gaps.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub struct DialogChromeLayout {
    pub left_pad: f32,
    pub top_pad: f32,
    pub right_pad: f32,
    pub bottom_pad: f32,
    pub title_dx: f32,
    pub title_dy: f32,
    pub close_dx: f32,
    pub sep_h: f32,
    pub body_top_gap: f32,
    pub btn_top_gap: f32,
    pub ok_cancel_gap: f32,
}

/// `1024x768` rectangles for the WON Internet Login / Init Failed screen (`LoginScreen`).
#[derive(Clone, Debug, PartialEq)]
pub struct LoginScreenLayout {
    pub top_left: [f32; 4],
    pub bottom_left: [f32; 4],
    pub right_panel: [f32; 4],
    pub right_divider: [f32; 4],
    pub status_bar: [f32; 4],
    pub init_retry_btn: [f32; 4],
    pub btn_lost_password: [f32; 4],
    pub btn_help: [f32; 4],
    pub btn_lost_username: [f32; 4],
    pub btn_announcements: [f32; 4],
    pub btn_other_multiplayer: [f32; 4],
    pub btn_back: [f32; 4],
}

/// `1024x768` rectangles for the WON Internet screens (`Root` overview, `InternetLobby`, `TOUDialog`, `CreditsDialog`).
#[derive(Clone, Debug, PartialEq)]
pub struct InternetLayout {
    // Root overview panels inside `tab_bg` (`[9, 104, 1015, 687]`)
    pub root_left_panel: [f32; 4],
    pub root_right_panel: [f32; 4],
    pub root_right_divider: [f32; 4],
    pub root_enter_btn: [f32; 4],
    // InternetLobby (`MainInternetTab.cfg` splitter layout inside `tab_bg`)
    pub rooms_panel: [f32; 4],
    pub games_panel: [f32; 4],
    pub splitter_bar: [f32; 4],
    pub chat_panel: [f32; 4],
    pub users_panel: [f32; 4],
    // `GenericDialog.cfg` modal overlays (`Dialog2.png`)
    pub tou_dialog: [f32; 4],
    pub credits_dialog: [f32; 4],
    pub lobby_modal: [f32; 4],
}

/// Complete pure-Rust WON Lobby skin and layout geometry.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct WonLayout {
    pub skin: WonSkinMetrics,
    pub root: RootChromeLayout,
    pub login: LoginScreenLayout,
    pub internet: InternetLayout,
    pub lan: LanLobbyLayout,
    pub staging: StagingLayout,
    pub dialog: DialogChromeLayout,
}

impl Default for WonLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl WonLayout {
    /// Standard `1024x768` WON Lobby geometry (used at runtime and in tests).
    pub fn new() -> Self {
        let skin = WonSkinMetrics {
            push_button_borders: WonBorders { edges: [10, 5, 10, 5], tile_horz: false, tile_vert: false },
            tab_button_borders: WonBorders { edges: [10, 5, 10, 5], tile_horz: false, tile_vert: false },
            header_button_borders: WonBorders { edges: [2, 2, 2, 2], tile_horz: true, tile_vert: false },
            tab_frame_borders: WonBorders { edges: [3, 3, 3, 3], tile_horz: false, tile_vert: false },
            combo_button_borders: WonBorders { edges: [1, 1, 1, 1], tile_horz: false, tile_vert: false },
            dialog_back_borders: WonBorders { edges: [25, 35, 25, 35], tile_horz: true, tile_vert: true },
            dialog_view_area: [20.0, 5.0, 20.0, 5.0],
            tab_bar_overlap: 1.0,
            tab_horz_offset: 2.0,
            text_normal: Color::WHITE,
            text_active: Color::from_rgb8(0xFF, 0xE9, 0xA0),
            text_disabled: Color::from_rgb8(0x99, 0x99, 0x99),
            hilight_bg: Color::from_rgb8(0x31, 0x6A, 0xC5),
            border_face: Color::from_rgb8(0x4F, 0x47, 0x4B),
            border_light: Color::WHITE,
            border_shadow: Color::from_rgb8(0xAC, 0xA8, 0x99),
            border_dark: Color::from_rgb8(0x71, 0x6F, 0x64),
        };
        let root = RootChromeLayout {
            tab_frame: [4.0, 99.0, 1020.0, 692.0],
            tab_bg: [9.0, 104.0, 1015.0, 687.0],
            top_tab_x: [[4.0, 144.0], [140.0, 280.0], [276.0, 416.0], [412.0, 552.0], [548.0, 688.0]],
            top_tab_inactive_x: [[6.0, 146.0], [142.0, 282.0], [278.0, 418.0], [414.0, 554.0], [550.0, 690.0]],
            top_tab_active_y: [30.0, 100.0],
            top_tab_inactive_y: [34.0, 104.0],
            game_logo: [853.0, 4.0, 1019.0, 97.0],
            sierra_logo: [11.0, 722.0, 92.0, 743.0],
            lower_banner_frame: [277.0, 702.0, 747.0, 764.0],
            lower_banner: [278.0, 703.0, 746.0, 763.0],
            lower_divider: [0.0, 696.0, 1024.0, 698.0],
            back_button: [874.0, 713.0, 1014.0, 753.0],
        };
        let lan = LanLobbyLayout {
            list_frame: [9.0, 104.0, 1015.0, 637.0],
            list_header: [11.0, 106.0, 1013.0, 156.0],
            list_body: [11.0, 156.0, 1013.0, 635.0],
            list_summary: [14.0, 665.0, 156.0, 683.0],
            player_name: [164.0, 656.0, 324.0, 678.0],
            btn_join: [545.0, 642.0, 685.0, 682.0],
            btn_host: [705.0, 642.0, 845.0, 682.0],
            btn_refresh: [865.0, 642.0, 1005.0, 682.0],
            col_icon_w: 40.0,
            col_skill_w: 50.0,
            col_address_w: 140.0,
            col_players_w: 70.0,
            col_ping_w: 50.0,
            create_modal: [353.0, 257.0, 670.0, 511.0],
            password_modal: [353.0, 290.0, 669.0, 466.0],
        };
        let staging = StagingLayout {
            game_label: [14.0, 106.0, 587.0, 123.0],
            chat_log: [14.0, 124.0, 587.0, 319.0],
            chat_input_box: [14.0, 324.0, 587.0, 349.0],
            chat_input: [16.0, 326.0, 524.0, 347.0],
            chat_send: [525.0, 326.0, 586.0, 348.0],
            start_btn: [596.0, 181.0, 723.0, 231.0],
            leave_btn: [596.0, 241.0, 723.0, 291.0],
            user_list: [735.0, 124.0, 1010.0, 315.0],
            kick_btn: [822.0, 320.0, 922.0, 349.0],
            bottom_tab_0: [14.0, 359.0, 139.0, 388.0],
            bottom_tab_1: [141.0, 361.0, 240.0, 387.0],
            bottom_frame: [14.0, 387.0, 1010.0, 682.0],
            options_col1_x: 39.0,
            options_col2_x: 228.0,
            options_col3_x: 417.0,
            options_y0: 396.0,
            options_row_step: 38.0,
            options_check_y0: 416.0,
            options_check_step: 28.0,
            player_name_w: 150.0,
            player_header_y: 396.0,
            player_row_y0: 417.0,
            player_row_step: 33.0,
            citizen_values: (1..=20).collect(),
        };
        let dialog = DialogChromeLayout {
            left_pad: 20.0,
            top_pad: 5.0,
            right_pad: 20.0,
            bottom_pad: 5.0,
            title_dx: 10.0,
            title_dy: 5.0,
            close_dx: -10.0,
            sep_h: 2.0,
            body_top_gap: 10.0,
            btn_top_gap: 10.0,
            ok_cancel_gap: 20.0,
        };
        let login = LoginScreenLayout {
            top_left: [157.0, 194.0, 502.0, 379.0],
            bottom_left: [157.0, 399.0, 502.0, 584.0],
            right_panel: [522.0, 194.0, 867.0, 584.0],
            right_divider: [527.0, 221.0, 862.0, 222.0],
            status_bar: [157.0, 594.0, 867.0, 694.0],
            init_retry_btn: [279.0, 330.0, 379.0, 359.0],
            btn_lost_password: [185.0, 496.0, 324.0, 525.0],
            btn_help: [334.0, 496.0, 473.0, 525.0],
            btn_lost_username: [185.0, 535.0, 324.0, 564.0],
            btn_announcements: [334.0, 535.0, 473.0, 564.0],
            btn_other_multiplayer: [547.0, 606.0, 697.0, 681.0],
            btn_back: [707.0, 606.0, 857.0, 681.0],
        };
        let internet = InternetLayout {
            root_left_panel: [19.0, 114.0, 504.0, 677.0],
            root_right_panel: [520.0, 114.0, 1005.0, 677.0],
            root_right_divider: [525.0, 141.0, 1000.0, 142.0],
            root_enter_btn: [35.0, 619.0, 295.0, 659.0],
            rooms_panel: [14.0, 109.0, 224.0, 390.0],
            games_panel: [232.0, 109.0, 1010.0, 390.0],
            splitter_bar: [14.0, 396.0, 1010.0, 424.0],
            chat_panel: [14.0, 430.0, 728.0, 682.0],
            users_panel: [736.0, 430.0, 1010.0, 682.0],
            tou_dialog: [222.0, 114.0, 802.0, 654.0],
            credits_dialog: [282.0, 164.0, 742.0, 604.0],
            lobby_modal: [252.0, 174.0, 772.0, 594.0],
        };
        WonLayout { skin, root, login, internet, lan, staging, dialog }
    }
}
