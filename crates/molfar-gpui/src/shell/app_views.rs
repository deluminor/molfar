//! Application destinations share one navigation and focus boundary.
use super::*;
use crate::{automations, inbox, notes};

pub(super) use crate::workspace::AppView;

impl Shell {
    pub(super) fn app_view_open(&self) -> bool {
        self.active_app_view.is_some()
    }

    pub(super) fn app_view_label(&self) -> Option<&'static str> {
        self.active_app_view.map(|view| match view {
            AppView::Home => "Home",
            AppView::Inbox => "Inbox",
            AppView::Notes => "Notes",
            AppView::Knowledge => "Knowledge",
            AppView::Automations => "Automations",
            AppView::Board => "Board",
        })
    }

    pub(super) fn app_title_tab(
        &self,
        view: AppView,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let active = self.active_app_view == Some(view);
        let close = active || width >= TAB_CLOSE_MIN_WIDTH;
        div()
            .id(SharedString::from(format!(
                "app-title-tab-{}",
                view.label()
            )))
            .debug_selector(move || format!("app-title-tab-{}", view.label()))
            .group("app-title-tab")
            .role(Role::Tab)
            .aria_label(view.label())
            .aria_selected(active)
            .cursor_pointer()
            .w(px(width))
            .h(px(TITLE_BAR_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .relative()
            .child(
                title_tab_plate(active, false)
                    .text_color(content(if active { 1. } else { 0.5 }))
                    .w_full()
                    .min_w_0()
                    .when(close && width >= TAB_CLOSE_MIN_WIDTH, |d| d.pr_7())
                    .when(width < NARROW_TAB, |d| {
                        d.px(px(((width - TAB_TILE.w) / 2.).max(0.)))
                    })
                    .gap(px(TAB_TILE_GAP))
                    .group_hover("app-title-tab", |s| {
                        s.text_color(content(1.)).bg(title_tab_fill(active, true))
                    })
                    .child(mark_tile(
                        &TAB_TILE,
                        Face::Neutral,
                        icon(view.icon(), 14.).text_color(crate::tab_tile::tile_ink()),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_size(px(TITLE_TAB_TEXT_SIZE))
                            .child(view.label()),
                    ),
            )
            .when(close, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!(
                            "close-app-tab-{}",
                            view.label()
                        )))
                        .debug_selector(move || format!("close-app-tab-{}", view.label()))
                        .role(Role::Button)
                        .aria_label(format!("Close {}", view.label()))
                        .absolute()
                        .right_1()
                        .top(px(10.))
                        .size(px(20.))
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .group_hover("app-title-tab", |s| s.opacity(1.))
                        .hover(|s| s.bg(content(0.1)))
                        .child(icon("close", 12.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_title_tabs(&[TitleTab::App(view)], None, window, cx);
                        })),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, _, cx| {
                    this.start_tab_drag(TitleTab::App(view), event, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.open_menu(
                        MenuTarget::AppTab(view),
                        Anchor::Point(event.position),
                        window,
                        cx,
                    )
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_title_tabs(&[TitleTab::App(view)], None, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if std::mem::take(&mut this.skip_tab_click) {
                    return;
                }
                this.open_title_tab(&TitleTab::App(view), window, cx);
            }))
    }
    /// Reads how many notes the store holds for the sidebar's Notes row.
    pub(super) fn load_note_count(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let work = cx
            .background_executor()
            .spawn(async move { locked(&store)?.list_notes().map(|notes| notes.len()) });
        cx.spawn(async move |this, cx| {
            let Ok(count) = work.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.note_count != Some(count) {
                    this.note_count = Some(count);
                    this.notify_sidebar(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn leave_app_views(&mut self, cx: &mut Context<Self>) {
        if self.active_app_view == Some(AppView::Knowledge)
            && let Some(knowledge) = &self.knowledge
        {
            knowledge.update(cx, |knowledge, cx| knowledge.set_visible(false, cx));
        }
        if self.active_app_view == Some(AppView::Notes)
            && let Some(notes) = &self.notes
        {
            notes.update(cx, |notes, cx| notes.flush(cx));
        }
        if self.active_app_view == Some(AppView::Home)
            && let Some(home) = &self.home
        {
            home.update(cx, |home, _| home.conceal());
        }
        self.active_app_view = None;
        self.invalidate_chrome(cx);
    }

    pub(super) fn close_app_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_app_views(cx);
        if self.workspace.active.is_none() {
            let previous = self
                .workspace
                .project_focus
                .get(&self.workspace.project)
                .copied()
                .filter(|id| self.workspace.tab_of(*id).is_some());
            if let Some(id) = previous {
                self.activate_session(id, window, cx);
            }
        }
        self.ensure_project_session(window, cx);
        self.update_chat_visibility(cx);
        self.sync_right_panel(cx);
        self.focus_active(window, cx);
        if let Some(tab) = self.active_title_tab(cx) {
            self.remember_title_tab(tab);
        }
        self.persist(cx);
        cx.notify();
    }

    pub(super) fn prepare_app_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_app_search(cx);
        self.close_preview(cx);
        self.close_menu(cx);
        self.suppress_knowledge_show = true;
        if self.settings.is_some() {
            self.close_settings(window, cx);
        }
        self.suppress_knowledge_show = false;
        if let Some(familiars) = self.familiars.clone() {
            familiars.update(cx, |familiars, cx| familiars.close(cx));
        }
        self.navigation_revision += 1;
        self.review_focused = false;
        self.pending_composer_focus = None;
    }

    pub(super) fn show_app_view(
        &mut self,
        view: AppView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_app_view != Some(view) {
            self.leave_app_views(cx);
        }
        self.active_app_view = Some(view);
        if !self.workspace.classic_layout {
            self.remember_title_tab(TitleTab::App(view));
            self.reveal_active_tab(cx);
        }
        self.update_chat_visibility(cx);
        self.sync_right_panel(cx);
        self.invalidate_chrome(cx);
        self.focus_app_view(window, cx);
        if view == AppView::Knowledge
            && let Some(knowledge) = &self.knowledge
        {
            knowledge.update(cx, |knowledge, cx| knowledge.set_visible(true, cx));
        }
        self.persist(cx);
        cx.notify();
    }

    pub(super) fn app_view_body(&self) -> Option<AnyElement> {
        match self.active_app_view? {
            AppView::Home => self.home.clone().map(IntoElement::into_any_element),
            AppView::Notes => self.notes.clone().map(IntoElement::into_any_element),
            AppView::Knowledge => self.knowledge.clone().map(IntoElement::into_any_element),
            AppView::Inbox => self.inbox.clone().map(IntoElement::into_any_element),
            AppView::Automations => self.automations.clone().map(IntoElement::into_any_element),
            AppView::Board => self.board.clone().map(|board| {
                board
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element()
            }),
        }
    }

    pub(super) fn focus_app_view(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let focus = match self.active_app_view {
            Some(AppView::Home) => self.home.as_ref().map(|view| view.focus_handle(cx)),
            Some(AppView::Notes) => self.notes.as_ref().map(|view| view.focus_handle(cx)),
            Some(AppView::Knowledge) => self.knowledge.as_ref().map(|view| view.focus_handle(cx)),
            Some(AppView::Inbox) => self.inbox.as_ref().map(|view| view.focus_handle(cx)),
            Some(AppView::Automations) => {
                self.automations.as_ref().map(|view| view.focus_handle(cx))
            }
            Some(AppView::Board) => self.board.as_ref().map(|view| view.focus_handle(cx)),
            None => return false,
        };
        if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
        true
    }

    pub(super) fn open_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_app_view(window, cx);
        if self.board.is_none() {
            let view = cx.new(|cx| crate::task_board::Board::new(self.store.clone(), cx));
            self.app_view_events.push(cx.subscribe_in(
                &view,
                window,
                |this, _, event: &crate::task_board::Event, window, cx| match event {
                    crate::task_board::Event::Close => this.close_app_view(window, cx),
                    crate::task_board::Event::Stage {
                        card_id,
                        updated_at,
                        action,
                    } => this.board_action(card_id.clone(), *updated_at, action.clone(), cx),
                    crate::task_board::Event::Deliver {
                        card_id,
                        updated_at,
                        method,
                    } => this.board_deliver(card_id.clone(), *updated_at, *method, cx),
                    crate::task_board::Event::Reject {
                        card_id,
                        updated_at,
                    } => this.board_reject(card_id.clone(), *updated_at, cx),
                    crate::task_board::Event::OpenSession(id) => {
                        this.open_board_session(id.clone(), cx)
                    }
                    crate::task_board::Event::ProjectFilter(project) => {
                        this.workspace.board_project_filter = project.clone();
                        this.persist(cx);
                    }
                    crate::task_board::Event::Settings(patch) => {
                        this.board_update_settings(patch.clone(), cx)
                    }
                },
            ));
            let remembered = self.workspace.board_project_filter.clone();
            view.update(cx, |view, _| view.restore_project_filter(remembered));
            self.board = Some(view);
        }
        if let Some(view) = &self.board {
            let cwd = self.workspace.project.clone();
            let projects = self.workspace.projects.clone();
            view.update(cx, |view, cx| {
                view.set_appearances(self.workspace.project_appearance.clone());
                view.set_context(cwd, projects);
                view.refresh(cx);
            });
        }
        self.show_app_view(AppView::Board, window, cx);
    }

    pub(super) fn open_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_app_view(window, cx);
        if self.notes.is_none() {
            let view = cx.new(|cx| notes::Notes::new(self.store.clone(), cx));
            self.app_view_events.push(cx.subscribe_in(
                &view,
                window,
                |this, _, event: &notes::Event, window, cx| match event {
                    notes::Event::Close => this.close_app_view(window, cx),
                    notes::Event::OpenSource(id) => this.open(*id, window, cx),
                    notes::Event::AddToChat(note) => this.note_to_chat(note.clone(), window, cx),
                },
            ));
            self.app_view_events
                .push(cx.observe(&view, |this, notes, cx| {
                    if let Some(count) = notes.read(cx).count()
                        && this.note_count != Some(count)
                    {
                        this.note_count = Some(count);
                        this.notify_sidebar(cx);
                    }
                }));
            self.notes = Some(view);
        }
        if let Some(notes) = &self.notes {
            let cwd = self.workspace.project.clone();
            let projects = self.workspace.projects.clone();
            notes.update(cx, |notes, cx| {
                notes.set_appearances(self.workspace.project_appearance.clone(), cx);
                notes.set_context(cwd, projects, cx);
                notes.refresh(cx);
            });
        }
        self.show_app_view(AppView::Notes, window, cx);
    }

    pub(super) fn ensure_vault(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Entity<crate::knowledge::VaultService> {
        if let Some(vault) = &self.vault {
            return vault.clone();
        }
        let directory = locked(&self.store)
            .ok()
            .and_then(|store| store.data_dir().map(|path| path.to_path_buf()))
            .unwrap_or_else(|| {
                std::env::temp_dir()
                    .join(format!("molfar-native-knowledge-{}", uuid::Uuid::new_v4()))
            });
        let vault = cx.new(|cx| crate::knowledge::VaultService::new(directory, cx));
        self.app_view_events.push(
            cx.subscribe(&vault, |shell, _, _: &crate::knowledge::VaultEvent, cx| {
                shell.sync_settings(cx)
            }),
        );
        self.vault = Some(vault.clone());
        vault
    }

    pub(super) fn add_confluence_context(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.workspace.active {
            self.close_app_view(window, cx);
            self.add_to_chat(id, text, cx);
        } else {
            self.create_session_target(
                self.default_choice(),
                false,
                None,
                Some(text.to_owned()),
                cx,
            );
        }
    }

    /// The Confluence reader shared with the Inbox's Confluence tab.
    pub(super) fn ensure_confluence(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::confluence::{Event, View};

        if self.confluence.is_some() {
            return;
        }
        let view = cx.new(|cx| View::new(self.store.clone(), self.secret_store.clone(), cx));
        self.app_view_events.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &Event, window, cx| match event {
                Event::Settings => {
                    this.open_settings(crate::settings::Section::Connections, window, cx)
                }
                Event::Close => this.close_app_view(window, cx),
                Event::AddToChat(text) => this.add_confluence_context(text, window, cx),
            },
        ));
        view.update(cx, |view, cx| view.reload(false, cx));
        self.confluence = Some(view);
    }

    /// Opens the Inbox on its Confluence tab, optionally at one page.
    pub(super) fn open_confluence(
        &mut self,
        page: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_inbox(window, cx);
        if let Some(inbox) = &self.inbox {
            inbox.update(cx, |inbox, cx| inbox.show_confluence(cx));
        }
        if let (Some(view), Some(page)) = (&self.confluence, page) {
            view.update(cx, |view, cx| view.open_page(page, false, cx));
        }
    }

    pub(super) fn open_knowledge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_app_view(window, cx);
        if self.knowledge.is_none() {
            let service = self.ensure_vault(cx);
            let view = cx.new(|cx| crate::knowledge::Knowledge::new(service, cx));
            self.app_view_events.push(cx.subscribe_in(
                &view,
                window,
                |this, _, event: &crate::knowledge::Event, window, cx| match event {
                    crate::knowledge::Event::Close => this.close_app_view(window, cx),
                    crate::knowledge::Event::BeginSend => this.capture_knowledge_destination(),
                    crate::knowledge::Event::AddToChat(context) => {
                        this.deliver_knowledge(context, window, cx);
                    }
                    crate::knowledge::Event::CancelSend => this.cancel_knowledge_delivery(cx),
                },
            ));
            self.knowledge = Some(view);
        }
        self.show_app_view(AppView::Knowledge, window, cx);
    }

    pub(super) fn open_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_app_view(window, cx);
        self.ensure_background_inbox(window, cx);
        if let Some(inbox) = &self.inbox {
            inbox.update(cx, |inbox, cx| inbox.refresh(cx));
        }
        self.show_app_view(AppView::Inbox, window, cx);
    }

    pub(super) fn ensure_background_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inbox.is_none() {
            let projects = self.workspace.projects.iter().map(Into::into).collect();
            let cwd = self.workspace.project.clone().into();
            self.ensure_confluence(window, cx);
            let confluence = self.confluence.clone();
            let view = cx.new(|cx| {
                let mut inbox = inbox::Inbox::new(self.store.clone(), projects, cwd, cx);
                if let Some(confluence) = confluence {
                    inbox.attach_confluence(confluence, cx);
                }
                inbox
            });
            self.app_view_events.push(cx.subscribe_in(
                &view,
                window,
                |this, _, event: &inbox::Event, window, cx| match event {
                    inbox::Event::Close => this.close_app_view(window, cx),
                    inbox::Event::ManageAtlassian => {
                        this.open_settings(crate::settings::Section::Connections, window, cx);
                    }

                    inbox::Event::OpenSession(id) => this.open(*id, window, cx),
                    inbox::Event::StartSession { item, prompt } => {
                        this.start_inbox_session(item.as_ref().clone(), prompt.clone(), cx);
                    }
                    inbox::Event::CreateCard { title, description } => {
                        this.create_jira_card(title.clone(), description.clone(), cx);
                    }
                    inbox::Event::AddToChat { text } => this.append_composer(text, cx),
                    inbox::Event::JiraNotice { text } => this.notice_composer(text, cx),
                    inbox::Event::ItemsChanged(items) => {
                        this.inbox_automation_events(items.clone(), cx)
                    }
                },
            ));
            self.app_view_events
                .push(cx.observe(&view, |this, inbox, cx| {
                    if let Some(automations) = &this.automations {
                        let connections = inbox
                            .read(cx)
                            .connection_statuses()
                            .into_iter()
                            .map(|(provider, (connected, _))| (provider, connected))
                            .collect();
                        automations
                            .update(cx, |view, cx| view.set_trigger_connections(connections, cx));
                    }
                    this.invalidate_chrome(cx);
                    this.sync_settings(cx);
                    cx.notify();
                }));
            self.inbox = Some(view);
        }
        if let Some(inbox) = &self.inbox {
            let projects = self.workspace.projects.iter().map(Into::into).collect();
            let cwd = self.workspace.project.clone().into();
            inbox.update(cx, |inbox, cx| {
                inbox.set_appearances(self.workspace.project_appearance.clone(), cx);
                inbox.set_context(projects, cwd, cx);
            });
        }
    }

    pub(super) fn open_automations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(service) = self.automation_state.service.clone() else {
            self.automation_state.open_requested = Some(self.navigation_revision);
            self.initialize_automations(cx);
            return;
        };
        self.prepare_app_view(window, cx);
        if self.automations.is_none() {
            let cwd = self.workspace.project.clone();
            let projects = self.workspace.projects.clone();
            let view = cx.new(|cx| automations::Automations::new(service, cwd, projects, cx));
            view.update(cx, |view, cx| view.set_database(self.store.clone(), cx));
            self.app_view_events.push(cx.subscribe_in(
                &view,
                window,
                |this, _, event: &automations::Event, window, cx| match event {
                    automations::Event::Close => this.close_app_view(window, cx),
                    automations::Event::Launch(run) => {
                        this.launch_automation(run.as_ref().clone(), true, cx)
                    }
                    automations::Event::OpenSession(id) => {
                        let native = locked(&this.store)
                            .ok()
                            .and_then(|store| store.resolve_existing_session_id(id));
                        if let Some(id) = native {
                            this.open(id, window, cx);
                        }
                    }
                },
            ));
            self.automations = Some(view);
        }
        if let Some(view) = &self.automations {
            let cwd = self.workspace.project.clone();
            let projects = self.workspace.projects.clone();
            view.update(cx, |view, cx| {
                view.set_appearances(self.workspace.project_appearance.clone(), cx);
                let connections = self
                    .inbox
                    .as_ref()
                    .map(|inbox| inbox.read(cx).connection_statuses())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(provider, (connected, _))| (provider, connected))
                    .collect();
                view.set_trigger_connections(connections, cx);
                view.set_context(cwd, projects, cx);
                view.refresh(cx);
            });
        }
        self.show_app_view(AppView::Automations, window, cx);
    }

    fn note_to_chat(
        &mut self,
        note: molfar_core::notes::Note,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cwd = note
            .source_cwd
            .clone()
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| self.workspace.project.clone());
        let choice = self.new_chat_choice(&cwd);
        let kind = choice.kind;
        let store = self.store.clone();
        let settings = molfar_core::agent::Settings {
            model: choice.model,
            effort: crate::conversation::preferred_effort(kind.id(), cx),
            access: self
                .workspace
                .preferences
                .default_access
                .as_deref()
                .map(molfar_core::agent::AccessMode::from_id)
                .unwrap_or_default(),
            account: crate::accounts::get(cx)
                .map(|accounts| accounts.read(cx).selected(kind, &cwd))
                .unwrap_or_default(),
            ..Default::default()
        };
        self.leave_app_views(cx);
        self.navigation_revision += 1;
        let revision = self.navigation_revision;
        let work = cx.background_executor().spawn(async move {
            let store = locked(&store)?;
            let mut summary = store.create(kind.id(), &cwd)?;
            if !note.title.trim().is_empty() {
                store.title(summary.id, &note.title)?;
                summary.title = note.title.clone();
            }
            store.save_agent_settings(summary.id, &settings)?;
            Ok::<_, String>((summary, settings, note))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok((summary, settings, note)) => {
                    let id = summary.id;
                    this.add(summary, cx);
                    this.sessions[&id].update(cx, |view, cx| {
                        view.seed_new_settings(settings, cx);
                        view.input.update(cx, |input, cx| {
                            input.set_text(format!("@note/{} ", note.slug), cx)
                        });
                    });
                    if this.navigation_revision == revision {
                        this.activate_session(id, window, cx);
                    }
                    this.persist(cx);
                }
                Err(error) => {
                    this.error = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
        self.update_chat_visibility(cx);
        self.focus_active(window, cx);
    }

    fn notice_composer(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(id) = self.workspace.active else {
            return;
        };
        let Some(session) = self.sessions.get(&id).cloned() else {
            return;
        };
        session.update(cx, |conversation, cx| {
            conversation.show_jira_notice(text, cx)
        });
    }

    fn append_composer(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(id) = self.workspace.active else {
            return;
        };
        let Some(session) = self.sessions.get(&id).cloned() else {
            return;
        };
        session.update(cx, |conversation, cx| conversation.append_draft(text, cx));
    }

    fn create_jira_card(&mut self, title: String, description: String, cx: &mut Context<Self>) {
        let project = self.workspace.project.to_string();
        if project.is_empty() {
            return;
        }
        let input = molfar_core::task_board::types::CardCreate {
            id: molfar_core::familiar::new_id(),
            project_cwd: project,
            title,
            description,
            acceptance_criteria: String::new(),
            base_ref: None,
        };
        let store = self.store.clone();
        let projects: Vec<String> = self.workspace.projects.iter().map(Into::into).collect();
        cx.background_executor()
            .spawn(async move {
                crate::runtime::locked(&store)?.board_create(&input, &projects)?;
                Ok::<(), String>(())
            })
            .detach();
    }

    fn start_inbox_session(
        &mut self,
        item: molfar_core::inbox::Item,
        prompt: String,
        cx: &mut Context<Self>,
    ) {
        let cwd = if item.project_path.is_empty() {
            self.workspace.project.clone()
        } else {
            item.project_path.clone()
        };
        let choice = self.new_chat_choice(&cwd);
        let kind = choice.kind;
        let settings = molfar_core::agent::Settings {
            model: choice.model,
            effort: crate::conversation::preferred_effort(kind.id(), cx),
            access: self
                .workspace
                .preferences
                .default_access
                .as_deref()
                .map(molfar_core::agent::AccessMode::from_id)
                .unwrap_or_default(),
            account: crate::accounts::get(cx)
                .map(|accounts| accounts.read(cx).selected(kind, &cwd))
                .unwrap_or_default(),
            operator_enabled: false,
            ..Default::default()
        };
        let store = self.store.clone();
        self.navigation_revision += 1;
        let revision = self.navigation_revision;
        let work = cx.background_executor().spawn(async move {
            if !std::path::Path::new(&cwd).is_dir() {
                return Err("Choose a project folder before starting work on this item".into());
            }
            let store = locked(&store)?;
            let mut summary = store.create(kind.id(), &cwd)?;
            summary.title = if item.provider == "jira" {
                item.identifier.clone()
            } else {
                format!("{} · {}", item.reference(), item.title)
            };
            summary.work_item = Some(item.work_item());
            store.title(summary.id, &summary.title)?;
            store.set_work_item(summary.id, summary.work_item.as_ref())?;
            store.save_agent_settings(summary.id, &settings)?;
            Ok::<_, String>((summary, settings, prompt))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok((summary, settings, prompt)) => {
                    let id = summary.id;
                    this.add(summary, cx);
                    this.sessions[&id]
                        .update(cx, |view, cx| view.quick_submit(prompt, settings, cx));
                    if this.navigation_revision == revision {
                        this.activate_session(id, window, cx);
                    }
                    this.persist(cx);
                }
                Err(error) => {
                    this.error = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
