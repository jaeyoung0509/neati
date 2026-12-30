//! Which agents wait for the person (#613).
//!
//! An agent's own hooks say when it asked for something, answered, was given
//! work or ended. This list keeps the last word of each session and forgets it
//! when the session moved on. It knows no process and reads no file: the
//! caller says what it found.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Sessions kept at once. The oldest leaves first.
const MOST_SESSIONS: usize = 64;
/// An answer older than this is no news to anyone.
const ANSWER_LASTS: u64 = 30 * 60;
/// A question nobody answered for this long belongs to a forgotten session.
const QUESTION_LASTS: u64 = 12 * 60 * 60;
/// The agent writes its question and the hook's own record around the same
/// time, so only later activity means the person answered.
const SETTLING: u64 = 5;
/// Shorter work ends while the person still looks at it.
const WORTH_ANNOUNCING: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum WaitKind {
    /// It may not go on without a permission.
    Approval,
    /// It asked a question.
    Input,
    /// It finished and answered.
    Answered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    Approval,
    Input,
    Answered,
    /// The person gave it work.
    Working,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionKey {
    pub tool_id: String,
    pub session_id: String,
}

/// One session that waits, with whatever `F` the caller needs to check it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait<F> {
    pub key: SessionKey,
    pub kind: WaitKind,
    pub since: u64,
    pub facts: F,
}

/// What the caller sees of a session now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionLook {
    /// Its process ended. Unknown counts as running.
    pub gone: bool,
    /// When the session last wrote something, if that could be read.
    pub last_activity: Option<u64>,
}

#[derive(Debug, Clone)]
struct Session<F> {
    seen: u64,
    working_since: Option<u64>,
    wait: Option<(WaitKind, u64)>,
    facts: F,
}

#[derive(Debug, Clone)]
pub struct WaitList<F> {
    sessions: HashMap<SessionKey, Session<F>>,
}

impl<F> Default for WaitList<F> {
    fn default() -> Self {
        Self {
            sessions: HashMap::new(),
        }
    }
}

impl<F: Clone> WaitList<F> {
    /// Takes one signal, and answers with a wait worth announcing.
    pub fn hear(&mut self, key: SessionKey, signal: Signal, facts: F, now: u64) -> Option<Wait<F>> {
        if signal == Signal::Ended {
            self.sessions.remove(&key);
            return None;
        }
        let before = self.sessions.remove(&key);
        let already = before.as_ref().and_then(|session| session.wait);
        let working_since = before.and_then(|session| session.working_since);
        let (kind, announce) = match signal {
            Signal::Working | Signal::Ended => (None, false),
            Signal::Approval => (Some(WaitKind::Approval), true),
            Signal::Input => (Some(WaitKind::Input), true),
            Signal::Answered => (
                Some(WaitKind::Answered),
                working_since.is_some_and(|since| now.saturating_sub(since) >= WORTH_ANNOUNCING),
            ),
        };
        // A repeated question keeps the time it was first asked.
        let wait = kind.map(|kind| match already {
            Some((asked, since)) if asked == kind => (kind, since),
            _ => (kind, now),
        });
        self.make_room();
        self.sessions.insert(
            key.clone(),
            Session {
                seen: now,
                working_since: match signal {
                    Signal::Working => Some(now),
                    Signal::Answered => None,
                    _ => working_since,
                },
                wait,
                facts: facts.clone(),
            },
        );
        let (kind, since) = wait?;
        (announce && already != wait).then_some(Wait {
            key,
            kind,
            since,
            facts,
        })
    }

    /// The sessions that still wait: questions first, then answers, each with
    /// the newest first. What no longer waits is forgotten.
    pub fn current(&mut self, now: u64, look: impl Fn(&F) -> SessionLook) -> Vec<Wait<F>> {
        self.sessions.retain(|_, session| {
            let Some((kind, since)) = session.wait else {
                return now.saturating_sub(session.seen) < QUESTION_LASTS;
            };
            let lasts = if kind == WaitKind::Answered {
                ANSWER_LASTS
            } else {
                QUESTION_LASTS
            };
            if now.saturating_sub(since) >= lasts {
                return false;
            }
            let seen = look(&session.facts);
            if seen.gone {
                return false;
            }
            // An allowed tool runs without a new prompt; its result in the
            // session is the only sign that the question was answered.
            if kind != WaitKind::Answered
                && seen
                    .last_activity
                    .is_some_and(|at| at > since.saturating_add(SETTLING))
            {
                session.wait = None;
            }
            true
        });
        let mut waits: Vec<Wait<F>> = self
            .sessions
            .iter()
            .filter_map(|(key, session)| {
                let (kind, since) = session.wait?;
                Some(Wait {
                    key: key.clone(),
                    kind,
                    since,
                    facts: session.facts.clone(),
                })
            })
            .collect();
        waits.sort_by(|left, right| {
            (left.kind == WaitKind::Answered)
                .cmp(&(right.kind == WaitKind::Answered))
                .then(right.since.cmp(&left.since))
                .then_with(|| left.key.session_id.cmp(&right.key.session_id))
        });
        waits
    }

    fn make_room(&mut self) {
        while self.sessions.len() >= MOST_SESSIONS {
            let Some(oldest) = self
                .sessions
                .iter()
                .min_by_key(|(_, session)| session.seen)
                .map(|(key, _)| key.clone())
            else {
                return;
            };
            self.sessions.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNNING: SessionLook = SessionLook {
        gone: false,
        last_activity: None,
    };

    fn key(session: &str) -> SessionKey {
        SessionKey {
            tool_id: "claude".into(),
            session_id: session.into(),
        }
    }

    fn kinds(list: &mut WaitList<()>, now: u64, look: SessionLook) -> Vec<WaitKind> {
        list.current(now, |()| look)
            .into_iter()
            .map(|wait| wait.kind)
            .collect()
    }

    #[test]
    fn a_question_waits_until_the_person_answers_it() {
        let mut list = WaitList::default();
        list.hear(key("a"), Signal::Working, (), 100);
        assert!(list.hear(key("a"), Signal::Approval, (), 110).is_some());
        assert_eq!(kinds(&mut list, 120, RUNNING), [WaitKind::Approval]);
        list.hear(key("a"), Signal::Working, (), 130);
        assert!(kinds(&mut list, 131, RUNNING).is_empty());
    }

    #[test]
    fn activity_after_the_question_means_it_was_allowed() {
        let at = |last_activity| SessionLook {
            gone: false,
            last_activity: Some(last_activity),
        };
        let mut list = WaitList::default();
        list.hear(key("a"), Signal::Approval, (), 100);
        assert_eq!(kinds(&mut list, 110, at(103)), [WaitKind::Approval]);
        assert!(kinds(&mut list, 120, at(119)).is_empty());
        // It goes on working, and its answer is still announced.
        list.hear(key("b"), Signal::Working, (), 100);
        list.hear(key("b"), Signal::Approval, (), 110);
        assert!(kinds(&mut list, 130, at(125)).is_empty());
        assert!(list.hear(key("b"), Signal::Answered, (), 160).is_some());
    }

    #[test]
    fn an_answer_is_announced_only_after_real_work() {
        let mut list = WaitList::default();
        list.hear(key("a"), Signal::Working, (), 100);
        assert!(list.hear(key("a"), Signal::Answered, (), 105).is_none());
        list.hear(key("a"), Signal::Working, (), 200);
        assert!(list.hear(key("a"), Signal::Answered, (), 260).is_some());
        // neati started in the middle of the work: nobody knows how long it was.
        assert!(list.hear(key("b"), Signal::Answered, (), 260).is_none());
    }

    #[test]
    fn the_same_question_is_announced_once_and_keeps_its_time() {
        let mut list = WaitList::default();
        assert!(list.hear(key("a"), Signal::Approval, (), 100).is_some());
        assert!(list.hear(key("a"), Signal::Approval, (), 140).is_none());
        assert_eq!(list.current(150, |()| RUNNING)[0].since, 100);
    }

    #[test]
    fn ended_gone_and_old_sessions_are_forgotten() {
        let mut list = WaitList::default();
        list.hear(key("ended"), Signal::Input, (), 100);
        list.hear(key("ended"), Signal::Ended, (), 101);
        assert!(kinds(&mut list, 102, RUNNING).is_empty());

        list.hear(key("gone"), Signal::Input, (), 100);
        let gone = SessionLook {
            gone: true,
            last_activity: None,
        };
        assert!(kinds(&mut list, 102, gone).is_empty());

        list.hear(key("old"), Signal::Answered, (), 100);
        assert_eq!(kinds(&mut list, 101, RUNNING), [WaitKind::Answered]);
        assert!(kinds(&mut list, 100 + ANSWER_LASTS, RUNNING).is_empty());
    }

    #[test]
    fn questions_come_before_answers_and_the_list_is_bounded() {
        let mut list = WaitList::default();
        list.hear(key("question"), Signal::Input, (), 100);
        list.hear(key("answer"), Signal::Answered, (), 200);
        assert_eq!(
            kinds(&mut list, 201, RUNNING),
            [WaitKind::Input, WaitKind::Answered]
        );
        for number in 0..200 {
            list.hear(key(&number.to_string()), Signal::Input, (), 300 + number);
        }
        assert_eq!(list.current(500, |()| RUNNING).len(), MOST_SESSIONS);
    }
}
