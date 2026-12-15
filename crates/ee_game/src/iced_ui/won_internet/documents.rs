//! InternetScreen.cfg's News and Help tabs. Both have one document without a history.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    News,
    Help,
}

impl Page {
    pub(super) fn index(self) -> usize {
        match self {
            Page::News => 3,
            Page::Help => 5,
        }
    }
}

#[derive(Default)]
pub(super) struct Reader {
    pub page: Option<Page>,
    query: String,
    case_sensitive: bool,
    paragraph: Option<usize>,
    status: String,
}

impl Reader {
    pub fn for_session(snapshot: &WonInternetSnapshot) -> Self {
        let tab = &snapshot.settings.common.default_tab;
        let mut reader = Self::default();
        if snapshot.is_logged_in && !tab.is_empty() {
            if *tab == snapshot.texts.news {
                reader.page = Some(Page::News);
            } else if *tab == snapshot.texts.help {
                reader.page = Some(Page::Help);
            }
        }
        reader
    }

    fn find(&mut self, text: &str, reverse: bool) {
        if self.query.is_empty() {
            return;
        }
        let fold = |s: &str| if self.case_sensitive { s.to_owned() } else { s.to_lowercase() };
        let needle = fold(&self.query);
        let matches: Vec<_> = text.split('\n').enumerate().filter(|(_, line)| fold(line).contains(&needle)).collect();
        if matches.is_empty() {
            self.status = "0 / 0".into();
            self.paragraph = None;
            return;
        }
        let n = matches.len();
        let current = matches.iter().position(|(i, _)| Some(*i) == self.paragraph);
        let next = if reverse { (current.unwrap_or(0) + n - 1) % n } else { current.map_or(0, |i| (i + 1) % n) };
        let (line, excerpt) = matches[next];
        self.paragraph = Some(line);
        self.status = format!("{} / {n}  {}", next + 1, excerpt.chars().take(45).collect::<String>());
    }
}

impl WonRootScreen {
    pub(super) fn open_document(&mut self, page: Page) {
        if self.can_select_tab() && self.reader.page != Some(page) {
            self.options = Default::default();
            self.snapshot.quick_play_selected = false;
            self.reader = Reader { page: Some(page), ..Default::default() };
        }
    }

    pub(super) fn can_select_tab(&self) -> bool {
        self.snapshot.is_logged_in
            && self.snapshot.sub_view == WonSubView::InternetLobby
            && self.lobby_modal == LobbyModal::None
    }

    pub(super) fn active_page(&self) -> Option<Page> {
        self.reader.page.filter(|_| self.can_select_tab())
    }

    pub(super) fn browse(&mut self, event: browser::Event) -> Vec<WonInternetAction> {
        use browser::Event::*;
        let Some(page) = self.active_page() else {
            return vec![];
        };
        let reader = &mut self.reader;
        match event {
            Refresh | Home => {
                reader.paragraph = None;
                reader.status.clear();
                return vec![WonInternetAction::ReloadDocuments];
            }
            FindChanged(query) => {
                reader.query = query.chars().take(80).collect();
                reader.paragraph = None;
                reader.status.clear();
            }
            ToggleCaseSensitive => {
                reader.case_sensitive = !reader.case_sensitive;
                reader.paragraph = None;
                reader.status.clear();
            }
            FindNext | FindPrev => {
                let docs = &self.snapshot.documents;
                let text = match page {
                    Page::News => &docs.news.text,
                    Page::Help => &docs.help.text,
                };
                reader.find(text, event == FindPrev);
            }
            Back | Forward | Stop => {}
        }
        Vec::new()
    }

    pub(super) fn push_document<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        page: Page,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let docs = &self.snapshot.documents;
        let view = browser::View {
            labels: &self.snapshot.texts.browser,
            state: match page {
                Page::News => &docs.news,
                Page::Help => &docs.help,
            },
            fonts: &self.fonts,
            lobby_fonts: &self.assets.fonts,
            won: &self.assets.won,
            query: &self.reader.query,
            case_sensitive: self.reader.case_sensitive,
            internet: true,
            selected: self.reader.paragraph,
            status: &self.reader.status,
        };
        layers.extend(view.layers(size, sx, sy).into_iter().map(|layer| layer.map(Message::Browse)));
    }
}
