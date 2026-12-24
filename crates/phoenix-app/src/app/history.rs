use crate::ui::chat::state::ChatActionsHost;
use super::*;

thread_local! {
    static COUNTED: std::cell::RefCell<std::collections::VecDeque<crate::model::Id>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

impl PhoenixApp {
    pub(crate) fn render_msg(&self, m: &Message, prev: Option<&Message>) -> RenderedMessage {
        let revealed = |i: usize| self.view.revealed.contains(&(m.id, i));
        let (parsed, mut blocks, mentions_me, preview, preview_mentions) =
            richtext::build(&m.content, &self.resolver_with_sounds(&m.soundboard_sounds, m.channel), self.me.id, &revealed);
        if m.send_state == crate::model::SendState::Failed {
            blocks = richtext::render_blocks(&parsed, &revealed, ui::chat::tk(crate::theme::generated::idx::TEXT_FEEDBACK_CRITICAL));
        }
        RenderedMessage {
            group_start: grouping::starts_group(prev, m, self.view.utc_offset),
            day_divider: (prev.is_none() || grouping::day_divider(prev, m, self.view.utc_offset))
                .then(|| format_day(m.timestamp)),
            time_full: format_time_full(m.timestamp),
            time_short: format_time_short(m.timestamp),
            blocks,
            mentions_me,
            preview,
            preview_mentions,
            parsed,
        }
    }

    pub(crate) fn insert_history(&mut self, ch: Id, page: Vec<Message>, older: bool, cx: &mut Context<Self>) {
        if !older {
            crate::perf::channel_messages_ready(ch.0, "load");
        }
        let mut entry = self.messages.remove(&ch).unwrap_or_default();
        entry.loading = false;
        entry.loaded_once = true;
        if page.len() < 50 {
            entry.reached_start = true;
        }
        let n = page.len();
        let mut all = page;
        if older {
            all.extend(std::mem::take(&mut entry.msgs));
        } else {
            phoenix_chat_ui::history_cache::merge_live_tail(&mut all, std::mem::take(&mut entry.msgs), |m| m.id);
        }
        let rendered: Vec<RenderedMessage> = if older {
            let mut r: Vec<_> = (0..n.min(all.len()))
                .map(|i| self.render_msg(&all[i], i.checked_sub(1).map(|p| &all[p])))
                .collect();
            let mut old = std::mem::take(&mut entry.rendered);
            if let Some(first) = old.first_mut()
                && n < all.len()
            {
                *first = self.render_msg(&all[n], n.checked_sub(1).map(|p| &all[p]));
            }
            r.extend(old);
            r
        } else {
            (0..all.len())
                .map(|i| self.render_msg(&all[i], i.checked_sub(1).map(|p| &all[p])))
                .collect()
        };
        entry.msgs = all;
        entry.rendered = rendered;
        let len = entry.msgs.len();
        self.messages.insert(ch, entry);
        if self.sel.channel == Some(ch) {
            if older {
                ui::chat::rows::prepend(&self.lists.message_list, ch, n, len);
            } else {
                self.lists.message_list.reset(len + 1);
            }
        }
        ChatActionsHost::resume_pending_jump(self, ch, cx);
        cx.notify();
    }

    pub fn append_message(&mut self, m: Message, cx: &mut Context<Self>) {
        crate::tts::on_message(self, &m);
        self.count_thread_message(&m, cx);
        if self.take_echo(&m, cx) {
            return;
        }
        ui::chat::welcome::record_message(self, &m);
        let ch = m.channel;
        let selected = self.sel.channel == Some(ch);
        let mention = phoenix_backend::reducers::events::pings_me(&m, self.me.id) && !self.nav.is_blocked(m.author);
        if let Some(t) = self.composing.typing.get_mut(&ch) {
            t.retain(|(u, _)| *u != m.author);
        }
        if self.messages.get(&ch).is_some_and(|e| e.detached) {
            if selected {
                let own = m.author == self.me.id;
                self.chat_note_incoming(ch, m.id, own, m.timestamp);
                if !own {
                    self.note_selected_unread(ch, m.author, mention);
                }
            }
            cx.notify();
            return;
        }
        let in_open_thread = self.chat.thread.as_ref().is_some_and(|t| t.thread.id == ch);
        let Some(mut entry) = self.messages.remove(&ch).or_else(|| in_open_thread.then(ChannelMessages::default)) else {
            if let Some(c) = self.channels.get_mut(&ch) {
                c.unread = true;
                if mention {
                    c.mentions += 1;
                }
            }
            return;
        };
        if entry.msgs.last().is_some_and(|l| l.id.0 >= m.id.0) && entry.index_of(m.id).is_some() {
            self.messages.insert(ch, entry);
            return;
        }
        let r = self.render_msg(&m, entry.msgs.last());
        let (own, ts, msg_id, author) = (m.author == self.me.id, m.timestamp, m.id, m.author);
        entry.msgs.push(m);
        entry.rendered.push(r);
        if !selected && entry.msgs.len() > phoenix_chat_ui::history_cache::MAX_BG_CHANNEL_MSGS {
            let drop_n = entry.msgs.len() - phoenix_chat_ui::history_cache::MAX_BG_CHANNEL_MSGS;
            entry.msgs.drain(..drop_n);
            entry.rendered.drain(..drop_n);
            entry.reached_start = false;
        }
        let len = entry.msgs.len();
        self.messages.insert(ch, entry);
        if selected {
            ui::chat::rows::insert(&self.lists.message_list, len, 1);
            self.chat_note_incoming(ch, msg_id, own, ts);
            if !own && !self.is_reading_channel(ch) {
                self.note_selected_unread(ch, author, mention);
            }
        } else if (!in_open_thread || !self.window_focused)
            && let Some(c) = self.channels.get_mut(&ch)
        {
            c.unread = true;
        }
        self.update_typing_label();
        cx.notify();
    }

    pub(crate) fn replace_message(&mut self, m: Message, cx: &mut Context<Self>) {
        let ch = m.channel;
        let Some(mut entry) = self.messages.remove(&ch) else { return };
        if let Some(ix) = entry.index_of(m.id) {
            entry.rendered[ix] = self.render_msg(&m, ix.checked_sub(1).map(|p| &entry.msgs[p]));
            entry.msgs[ix] = m;
            if self.sel.channel == Some(ch) {
                ui::chat::rows::refresh(&self.lists.message_list, ix + 1);
            }
        }
        self.messages.insert(ch, entry);
        cx.notify();
    }

    pub(crate) fn attach_thread_to_message(&mut self, ch: Id, msg: Id, thread: crate::model::ThreadRef, cx: &mut Context<Self>) {
        let Some(m) = self.messages.get_mut(&ch).and_then(|e| {
            let ix = phoenix_chat_ui::history_cache::attach_thread(&mut e.msgs, msg, thread)?;
            Some(e.msgs[ix].clone())
        }) else {
            return;
        };
        self.replace_message(m, cx);
    }

    pub(crate) fn count_thread_message(&mut self, m: &crate::model::Message, cx: &mut Context<Self>) {
        let thread = m.channel;
        if m.id == thread {
            return;
        }
        let parent = match self.channels.get(&thread) {
            Some(c) => c.parent,
            None => self.messages.iter().find(|(_, e)| e.index_of(thread).is_some()).map(|(ch, _)| *ch),
        };
        let in_forum = self.parity.forums.values().any(|v| v.posts.iter().chain(v.archived.iter()).any(|p| p.thread == thread));
        let starter_at = parent
            .and_then(|p| self.messages.get(&p))
            .and_then(|e| e.msgs.iter().position(|s| s.thread.as_ref().is_some_and(|t| t.id == thread)));
        if starter_at.is_none() && !in_forum {
            return;
        }
        let fresh = COUNTED.with_borrow_mut(|seen| {
            if seen.contains(&m.id) {
                return false;
            }
            if seen.len() >= 256 {
                seen.pop_front();
            }
            seen.push_back(m.id);
            true
        });
        if !fresh {
            return;
        }
        if in_forum {
            for v in self.parity.forums.values_mut() {
                for p in v.posts.iter_mut().chain(v.archived.iter_mut()).filter(|p| p.thread == thread) {
                    p.message_count += 1;
                    p.last_message = Some(m.id);
                }
            }
            cx.notify();
        }
        let (Some(p), Some(ix)) = (parent, starter_at) else { return };
        let Some(starter) = self.messages.get_mut(&p).and_then(|e| e.msgs.get_mut(ix)) else { return };
        if let Some(t) = starter.thread.as_mut() {
            t.message_count += 1;
        }
        let starter = starter.clone();
        let user = self.users.get(&m.author);
        let name = m
            .author_nick
            .clone()
            .or_else(|| user.map(|u| if u.display_name.is_empty() { u.name.clone() } else { u.display_name.clone() }))
            .unwrap_or_default();
        let avatar = user.map(|u| u.avatar.clone()).unwrap_or(crate::model::ImageRef::Default(0));
        crate::thread_recent::set(thread, crate::thread_recent::Recent { author: m.author, name, avatar, content: m.content.clone(), ts: m.timestamp });
        self.replace_message(starter, cx);
    }

    pub(crate) fn rerender_mentions_of(&mut self, users: &[u64]) {
        if users.is_empty() {
            return;
        }
        let pats: Vec<String> = users.iter().flat_map(|u| [format!("<@{u}>"), format!("<@!{u}>")]).collect();
        self.rerender_matching(&pats);
    }

    pub(crate) fn rerender_channel_mentions_of(&mut self, channels: &[u64]) {
        let pats: Vec<String> = channels.iter().map(|c| format!("<#{c}>")).collect();
        self.rerender_matching(&pats);
    }

    pub(super) fn rerender_matching(&mut self, pats: &[String]) {
        if pats.is_empty() {
            return;
        }
        ui::chat::clear_reply_previews();
        let chans: Vec<Id> = self.messages.keys().copied().collect();
        for ch in chans {
            let Some(mut entry) = self.messages.remove(&ch) else { continue };
            for ix in 0..entry.msgs.len().min(entry.rendered.len()) {
                if pats.iter().any(|p| entry.msgs[ix].content.contains(p.as_str())) {
                    entry.rendered[ix] = self.render_msg(&entry.msgs[ix], ix.checked_sub(1).map(|p| &entry.msgs[p]));
                    if self.sel.channel == Some(ch) {
                        ui::chat::rows::refresh(&self.lists.message_list, ix + 1);
                    }
                }
            }
            self.messages.insert(ch, entry);
        }
    }

    pub fn reveal_spoiler(&mut self, msg: Id, spoiler: usize, cx: &mut Context<Self>) {
        self.view.revealed.insert((msg, spoiler));
        cx.notify();
        let Some(ch) = self.sel.channel else { return };
        if let Some(m) = self
            .messages
            .get(&ch)
            .and_then(|e| e.msgs.iter().find(|x| x.id == msg).cloned())
        {
            self.replace_message(m, cx);
        }
    }

    pub(super) fn announce_mention(&self, channel: Id) {
        let Some(ch) = self.channels.get(&channel) else { return };
        let dm = ch.guild.is_none();
        let group = self.nav.extras.get(&channel).is_some_and(|e| e.recipients > 1 || e.group_icon.is_some());
        let info = ui::a11y::ChannelInfo { unread: ch.unread, mentions: ch.mentions.max(1), ..Default::default() };
        ui::a11y::announce(ui::a11y::channel(ui::a11y::Kind::of(ch.kind, dm, group), &ch.name, &info), false);
    }
}
