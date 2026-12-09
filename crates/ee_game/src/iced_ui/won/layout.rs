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
    pub btn_add: [f32; 4],
    pub btn_remove: [f32; 4],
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

/// `1024x768` rectangles for the WON LAN Options tab (`LanOptions.cfg` / `CommonOptions.cfg`).
#[derive(Clone, Debug, PartialEq)]
pub struct LanOptionsLayout {
    pub outer_frame: [f32; 4],
    pub common_frame: [f32; 4],
    pub common_title: [f32; 4],
    pub check_x0: f32,
    pub check_x1: f32,
    pub check_y0: f32,
    pub check_h: f32,
    pub check_step: f32,
    pub default_tab_combo: [f32; 4],
    pub default_tab_label: [f32; 4],
    pub speed_combo: [f32; 4],
    pub speed_label: [f32; 4],
    pub username_combo: [f32; 4],
    pub username_label: [f32; 4],
    pub btn_add_user: [f32; 4],
    pub btn_remove_user: [f32; 4],
    pub network_frame: [f32; 4],
    pub network_title: [f32; 4],
    pub public_addr: [f32; 4],
    pub local_addr: [f32; 4],
    pub broadcast_port: [f32; 4],
    pub btn_change_port: [f32; 4],
    pub btn_choose_adapter: [f32; 4],
    pub btn_reset_filters: [f32; 4],
    pub btn_restore_defaults: [f32; 4],
}

/// `1024x768` rectangles for the WON LAN Help tab (`GameBrowserCtrl.cfg`).
#[derive(Clone, Debug, PartialEq)]
pub struct LanHelpLayout {
    pub backdrop: [f32; 4],
    pub browser: [f32; 4],
    pub btn_back: [f32; 4],
    pub btn_forward: [f32; 4],
    pub btn_stop: [f32; 4],
    pub btn_refresh: [f32; 4],
    pub btn_home: [f32; 4],
    pub status_label: [f32; 4],
    pub status_box: [f32; 4],
    pub find_frame: [f32; 4],
    pub find_title: [f32; 4],
    pub find_input: [f32; 4],
    pub find_case: [f32; 4],
    pub btn_find_next: [f32; 4],
    pub btn_find_prev: [f32; 4],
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
    /// 6-tab `InternetScreen` top tab bar (`Quick Play`, `Lobby`, `Game`, `Community`, `Options`, `Help`).
    pub internet_tab_x: [[f32; 2]; 6],
    pub internet_tab_inactive_x: [[f32; 2]; 6],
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
    pub options: LanOptionsLayout,
    pub help: LanHelpLayout,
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
            btn_add: [225.0, 642.0, 365.0, 682.0],
            btn_remove: [385.0, 642.0, 525.0, 682.0],
            btn_join: [545.0, 642.0, 685.0, 682.0],
            btn_host: [705.0, 642.0, 845.0, 682.0],
            btn_refresh: [865.0, 642.0, 1005.0, 682.0],
            col_icon_w: 40.0,
            col_skill_w: 50.0,
            col_address_w: 140.0,
            col_players_w: 70.0,
            col_ping_w: 50.0,
            create_modal: [353.0, 257.0, 670.0, 511.0],
            // the lobby's PasswordDialog (PasswordDialog.cfg in GenericDialog.cfg, sized by its 150-wide input and its
            // two 100-wide buttons), measured from the lobby's own frame at 1024 x 768
            password_modal: [377.0, 324.0, 647.0, 443.0],
        };
        let options = LanOptionsLayout {
            outer_frame: [9.0, 104.0, 1015.0, 687.0],
            common_frame: [264.0, 154.0, 760.0, 433.0],
            common_title: [273.0, 165.0, 500.0, 187.0],
            check_x0: 284.0,
            check_x1: 515.0,
            check_y0: 195.0,
            check_h: 20.0,
            check_step: 34.0,
            default_tab_combo: [524.0, 191.0, 639.0, 214.0],
            default_tab_label: [644.0, 191.0, 752.0, 214.0],
            speed_combo: [524.0, 219.0, 639.0, 242.0],
            speed_label: [644.0, 219.0, 752.0, 242.0],
            username_combo: [524.0, 247.0, 675.0, 270.0],
            username_label: [680.0, 247.0, 752.0, 270.0],
            btn_add_user: [525.0, 275.0, 578.0, 304.0],
            btn_remove_user: [583.0, 275.0, 664.0, 304.0],
            network_frame: [377.0, 443.0, 647.0, 598.0],
            network_title: [386.0, 454.0, 640.0, 476.0],
            public_addr: [386.0, 476.0, 640.0, 494.0],
            local_addr: [386.0, 496.0, 640.0, 514.0],
            broadcast_port: [386.0, 524.0, 556.0, 544.0],
            btn_change_port: [559.0, 520.0, 637.0, 549.0],
            btn_choose_adapter: [405.0, 559.0, 618.0, 588.0],
            btn_reset_filters: [742.0, 648.0, 854.0, 677.0],
            btn_restore_defaults: [864.0, 648.0, 1005.0, 677.0],
        };
        let help = LanHelpLayout {
            backdrop: [9.0, 104.0, 1015.0, 687.0],
            browser: [9.0, 104.0, 1015.0, 579.0],
            btn_back: [10.0, 589.0, 93.0, 618.0],
            btn_forward: [102.0, 589.0, 186.0, 618.0],
            btn_stop: [195.0, 589.0, 279.0, 618.0],
            btn_refresh: [288.0, 589.0, 371.0, 618.0],
            btn_home: [381.0, 589.0, 464.0, 618.0],
            status_label: [10.0, 650.0, 100.0, 666.0],
            status_box: [10.0, 668.0, 733.0, 687.0],
            find_frame: [744.0, 596.0, 1014.0, 687.0],
            find_title: [752.0, 589.0, 784.0, 605.0],
            find_input: [754.0, 614.0, 904.0, 635.0],
            find_case: [756.0, 644.0, 904.0, 664.0],
            btn_find_next: [914.0, 614.0, 1005.0, 643.0],
            btn_find_prev: [914.0, 648.0, 1005.0, 677.0],
        };
        let staging = StagingLayout {
            game_label: [14.0, 106.0, 587.0, 123.0],
            chat_log: [14.0, 124.0, 587.0, 319.0],
            chat_input_box: [14.0, 324.0, 587.0, 349.0],
            chat_input: [16.0, 326.0, 524.0, 347.0],
            chat_send: [525.0, 326.0, 586.0, 347.0],
            start_btn: [596.0, 181.0, 722.0, 231.0],
            leave_btn: [596.0, 241.0, 722.0, 291.0],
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
            internet_tab_x: [
                [4.0, 144.0],
                [140.0, 280.0],
                [276.0, 416.0],
                [412.0, 552.0],
                [548.0, 688.0],
                [684.0, 824.0],
            ],
            internet_tab_inactive_x: [
                [6.0, 146.0],
                [142.0, 282.0],
                [278.0, 418.0],
                [414.0, 554.0],
                [550.0, 690.0],
                [686.0, 826.0],
            ],
            tou_dialog: [307.0, 153.0, 717.0, 614.0],
            credits_dialog: [342.0, 225.0, 682.0, 543.0],
            lobby_modal: [252.0, 174.0, 772.0, 594.0],
        };
        WonLayout { skin, root, login, internet, lan, options, help, staging, dialog }
    }
}
