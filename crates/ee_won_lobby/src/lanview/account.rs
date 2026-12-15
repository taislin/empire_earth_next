//! Forward the form values to AccountLogic. The account flow owns validation of the server
//! response, terms, status dialogs and the eventual transition to the Internet lobby.

use crate::account_data::{Command, Fields};
use crate::logics::EeWonLogicCall;
use ee_won_core::text::WonText;

/// The login name selector uses the persisted map order and initially highlights the
/// most recently used name. Neither passwords nor internal user records leave persistence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginNames {
    pub names: Vec<String>,
    pub selected: Option<usize>,
}

pub fn login_names() -> LoginNames {
    if super::on_login_screen() {
        crate::persistobj::login_names()
    } else {
        LoginNames::default()
    }
}

/// The two assistance panels select different AccountLogic events and text encodings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountHelp {
    Password,
    Username,
}

#[derive(Clone, Copy)]
pub(super) enum AccountPanel {
    Create = 1,
    Password,
    Username,
}

pub(super) fn show_panel(panel: AccountPanel) {
    if super::on_login_screen() {
        if let Some(account) = crate::lobbyprv::account() {
            account.call(EeWonLogicCall::AcctControl, panel as isize, 0, 0);
        }
    }
}

impl AccountHelp {
    pub fn open(self) {
        show_panel(match self {
            Self::Password => AccountPanel::Password,
            Self::Username => AccountPanel::Username,
        });
    }

    pub fn valid(self, input: &str) -> bool {
        match self {
            Self::Password => input.trim().chars().count() >= 2,
            Self::Username => crate::account_validation::is_valid_email(input.trim().as_bytes()),
        }
    }
}

pub enum AccountRequest<'a> {
    Help(AccountHelp, &'a str),
    Login { username: &'a str, password: &'a str, remember: bool },
    Create { username: &'a str, password: &'a str, email: &'a str, month: u8, day: u8, year: u16, newsletter: bool },
}

fn wide(value: &str) -> Vec<u8> {
    if ee_won_core::guistring::WCHAR == 2 {
        value.encode_utf16().flat_map(u16::to_ne_bytes).collect()
    } else {
        value.chars().flat_map(|c| (c as u32).to_ne_bytes()).collect()
    }
}

impl AccountRequest<'_> {
    fn payload(&self) -> (Command, Fields) {
        let mut values = Fields::default();
        let kind = match *self {
            Self::Help(AccountHelp::Password, name) => {
                values.username = wide(name.trim());
                Command::LostPassword
            }
            Self::Help(AccountHelp::Username, mail) => {
                values.email = WonText::from_utf16(&mail.trim().encode_utf16().collect::<Vec<_>>()).narrow();
                Command::LostUsername
            }
            Self::Login { username, password, remember } => {
                values.username = wide(username);
                values.password = wide(password);
                values.remember = remember;
                Command::Login
            }
            Self::Create { username, password, email, month, day, year, newsletter } => {
                values.username = wide(username);
                values.password = wide(password);
                values.email = WonText::from_utf16(&email.encode_utf16().collect::<Vec<_>>()).narrow();
                values.month = month;
                values.day = day;
                values.year = year;
                values.newsletter = newsletter;
                Command::Create
            }
        };
        (kind, values)
    }

    fn allowed(&self, page: crate::gameprv::LoginPage) -> bool {
        use crate::gameprv::LoginPage::*;
        match *self {
            Self::Login { .. } => true,
            Self::Create { .. } => page == CreateAccount,
            Self::Help(kind, input) => {
                kind.valid(input)
                    && matches!(
                        (kind, page),
                        (AccountHelp::Password, LostPassword) | (AccountHelp::Username, LostUsername)
                    )
            }
        }
    }
}

pub fn submit_account(request: AccountRequest<'_>) {
    if !super::on_login_screen() || !request.allowed(crate::gameprv::login_page()) {
        return;
    }
    if matches!(request, AccountRequest::Login { .. }) && !crate::gameprv::login_enabled() {
        return;
    }
    let Some(account) = crate::lobbyprv::account() else { return };
    let (ty, values) = request.payload();
    account.submit_account(ty, values);
}

/// Latest reply from the account server. The revision changes even when two
/// queries return the same values, so either can replace a local draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountProfile {
    pub email: String,
    pub newsletter: bool,
    pub revision: u64,
    pub password_error: bool,
}

pub fn account_profile() -> AccountProfile {
    crate::gameprv::account_profile()
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct ProfileUpdate {
    pub password: String,
    pub email: String,
    pub newsletter: bool,
}

impl std::fmt::Debug for ProfileUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileUpdate").finish_non_exhaustive()
    }
}

impl ProfileUpdate {
    fn payload(&self) -> Fields {
        let text = |value: &str| WonText::from_utf16(&value.encode_utf16().collect::<Vec<_>>());
        Fields {
            email: text(&self.email).narrow(),
            new_password: text(&self.password),
            newsletter: self.newsletter,
            ..Fields::default()
        }
    }

    pub fn valid_password(&self) -> bool {
        self.password.is_empty() || (4..=65).contains(&self.password.chars().count())
    }
    pub fn valid_email(&self) -> bool {
        self.email.is_empty()
            || (self.email.chars().count() <= 256 && crate::account_validation::is_valid_email(self.email.as_bytes()))
    }
}

/// The original form allows a query regardless of any unfinished edits.
pub fn request_profile(current: &str, update: Option<&ProfileUpdate>) {
    if !super::on_internet_screen() || !crate::gameprv::allow_profile_request(current) {
        return;
    }
    let Some(account) = crate::lobbyprv::account() else { return };
    let Some(update) = update else {
        account.query_account();
        return;
    };
    if !update.valid_password() || !update.valid_email() {
        return;
    }
    account.submit_account(Command::Update, update.payload());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_payload_owns_the_form_values_without_gui_strings() {
        let input =
            ProfileUpdate { email: "example@example.org".into(), password: "example-🌐".into(), newsletter: true };
        let fields = input.payload();
        drop(input);
        assert_eq!(fields.email, b"example@example.org");
        assert_eq!(fields.new_password.to_string(), "example-🌐");
        assert!(fields.newsletter);
        assert_eq!(Command::recorded(100040), Some(Command::Query));
        assert_eq!(Command::recorded(100060), Some(Command::Update));
    }

    #[test]
    fn profile_changes_allow_blank_fields_and_validate_edits() {
        let mut update = ProfileUpdate::default();
        assert!(update.valid_password() && update.valid_email());
        update.password = "123".into();
        update.email = "bad".into();
        assert!(!update.valid_password() && !update.valid_email());
        update.password.push('4');
        update.email = "a@b.c".into();
        assert!(update.valid_password() && update.valid_email());
        assert!(!format!("{update:?}").contains(&update.password));
    }

    #[test]
    fn help_uses_the_current_panel_and_its_event_encoding() {
        use crate::gameprv::LoginPage::*;
        for (kind, input, page, bytes) in [
            (AccountHelp::Password, "Māra", LostPassword, wide("Māra")),
            (AccountHelp::Username, "a@example.org", LostUsername, b"a@example.org".to_vec()),
        ] {
            let request = AccountRequest::Help(kind, input);
            assert!(request.allowed(page));
            assert!(!request.allowed(Announcements));
            assert!(!AccountRequest::Help(kind, " ").allowed(page));
            let (event_id, values) = request.payload();
            assert_eq!(Some(event_id), Command::recorded(if kind == AccountHelp::Password { 100018 } else { 100019 }));
            assert_eq!(if kind == AccountHelp::Password { values.username } else { values.email }, bytes);
        }
    }

    #[test]
    fn a_pending_request_outlives_submission_and_expires_with_its_last_waiter() {
        use crate::account_data::{with_fields, HeldRequest};
        let request = AccountRequest::Login { username: "Player", password: "example", remember: true };
        let held = HeldRequest::new(request.payload().1);
        let id = held.raw();
        let terms = HeldRequest::retain(id).expect("terms dialog");
        drop(held);
        let status = HeldRequest::retain(id).expect("status dialog");
        drop(terms);
        assert_eq!(with_fields(status.raw(), |v| v.username.clone()), Some(wide("Player")));
        drop(status);
        let next = HeldRequest::new(Fields::default());
        assert_ne!(next.raw(), id);
        assert!(HeldRequest::retain(id).is_none());
        assert!(with_fields(id, |_| ()).is_none());
    }

    #[test]
    fn account_fields_are_owned_until_the_logic_finishes() {
        let request = AccountRequest::Create {
            username: "Māra",
            password: "example",
            email: "a@example.org",
            month: 9,
            day: 23,
            year: 1985,
            newsletter: true,
        };
        let (ty, values) = request.payload();
        assert_eq!(Some(ty), Command::recorded(100010));
        assert_eq!(values.username, wide("Māra"));
        assert_eq!(values.email, b"a@example.org");
        assert_eq!((values.month, values.day, values.year, values.newsletter), (9, 23, 1985, true));
    }

    #[test]
    fn login_values_are_wide_and_remember_is_explicit() {
        let request = AccountRequest::Login { username: "Player", password: "example", remember: true };
        let (ty, values) = request.payload();
        assert_eq!(Some(ty), Command::recorded(100035));
        assert_eq!(values.password, wide("example"));
        assert!(values.remember);
    }
}
