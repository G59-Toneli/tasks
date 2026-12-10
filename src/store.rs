use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Task {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub done: bool,
    /// `Some(id)` makes this a sub-card of `id`.
    #[serde(default)]
    pub parent: Option<u64>,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub done_at: u64,
    /// Manual order among siblings (main cards, or the sub-cards of one card). Lower comes first.
    #[serde(default = "unset_rank")]
    pub rank: f64,
}

fn unset_rank() -> f64 {
    f64::NAN
}

#[derive(Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub tasks: Vec<Task>,
    /// UI preference: dark mode.
    #[serde(default)]
    pub dark: bool,
    #[serde(skip)]
    path: PathBuf,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn data_path() -> PathBuf {
    if let Some(p) = std::env::var_os("TASKS_DATA") {
        return p.into();
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tasks").join("tasks.json")
}

impl Store {
    pub fn load() -> Self {
        let path = data_path();
        let mut store = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Store>(&bytes) {
                Ok(s) => s,
                Err(e) => {
                    // Never overwrite a file we could not read: move it aside.
                    let aside = path.with_extension(format!("corrupt-{}.json", now()));
                    let _ = fs::rename(&path, &aside);
                    eprintln!("tasks: {} is invalid ({e}); moved to {}", path.display(), aside.display());
                    Store::default()
                }
            },
            Err(_) => Store::default(),
        };
        // Files from before manual order: keep the order they showed (main newest first,
        // sub-cards oldest first).
        for t in store.tasks.iter_mut().filter(|t| !t.rank.is_finite()) {
            t.rank = if t.parent.is_none() { -(t.id as f64) } else { t.id as f64 };
        }
        let max = store.tasks.iter().map(|t| t.id).max().unwrap_or(0);
        store.next_id = store.next_id.max(max + 1);
        store.path = path;
        store
    }

    /// Atomic write: temp file + fsync + rename. A crash never leaves a half-written file.
    pub fn save(&self) {
        let res = (|| -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = self.path.with_extension("json.tmp");
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec(self).map_err(std::io::Error::other)?)?;
            f.sync_all()?;
            fs::rename(&tmp, &self.path)
        })();
        if let Err(e) = res {
            eprintln!("tasks: save failed: {e}");
        }
    }

    pub fn add(&mut self, title: String, note: String, parent: Option<u64>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        // New main cards go on top; new sub-cards go at the bottom of their card.
        let rank = match parent {
            None => self.first_rank(None) - 1.0,
            Some(_) => self.last_rank(parent) + 1.0,
        };
        self.tasks.push(Task { id, title, note, done: false, parent, created: now(), done_at: 0, rank });
        id
    }

    fn siblings(&self, parent: Option<u64>) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(move |t| t.parent == parent)
    }
    fn first_rank(&self, parent: Option<u64>) -> f64 {
        self.siblings(parent).map(|t| t.rank).fold(0.0, f64::min)
    }
    fn last_rank(&self, parent: Option<u64>) -> f64 {
        self.siblings(parent).map(|t| t.rank).fold(0.0, f64::max)
    }

    /// Open siblings in display order (by rank).
    pub fn ordered(&self, parent: Option<u64>, done: bool) -> Vec<u64> {
        let mut v: Vec<&Task> = self.siblings(parent).filter(|t| t.done == done).collect();
        v.sort_by(|a, b| a.rank.total_cmp(&b.rank));
        v.into_iter().map(|t| t.id).collect()
    }

    /// Moves `id` under `parent` (None = main card), placed right before `before`,
    /// or at the end when `before` is None. Same nesting rules as `set_parent`.
    pub fn move_to(&mut self, id: u64, parent: Option<u64>, before: Option<u64>) -> bool {
        if !self.set_parent(id, parent) {
            return false;
        }
        let order: Vec<u64> = {
            let mut v: Vec<&Task> =
                self.siblings(parent).filter(|t| t.id != id && !t.done).collect();
            v.sort_by(|a, b| a.rank.total_cmp(&b.rank));
            v.into_iter().map(|t| t.id).collect()
        };
        let rank_of = |s: &Self, x: u64| s.tasks.iter().find(|t| t.id == x).map(|t| t.rank);
        let rank = match before.and_then(|b| order.iter().position(|x| *x == b)) {
            Some(0) => rank_of(self, order[0]).unwrap_or(0.0) - 1.0,
            Some(i) => {
                let (a, b) = (rank_of(self, order[i - 1]).unwrap(), rank_of(self, order[i]).unwrap());
                (a + b) / 2.0
            }
            None => order.last().and_then(|x| rank_of(self, *x)).unwrap_or(0.0) + 1.0,
        };
        if let Some(t) = self.get_mut(id) {
            t.rank = rank;
        }
        true
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    /// Completing a card completes its sub-cards too: a finished card has no open work.
    /// Reopening a card reopens only that card.
    pub fn toggle(&mut self, id: u64) {
        let Some(t) = self.get_mut(id) else { return };
        t.done = !t.done;
        t.done_at = if t.done { now() } else { 0 };
        if t.done {
            let ts = t.done_at;
            for c in self.tasks.iter_mut().filter(|c| c.parent == Some(id) && !c.done) {
                c.done = true;
                c.done_at = ts;
            }
        }
    }

    /// Deletes a card and all its sub-cards. Returns what was removed, for undo.
    pub fn delete(&mut self, id: u64) -> Vec<Task> {
        let mut doomed = vec![id];
        let mut i = 0;
        while i < doomed.len() {
            let p = doomed[i];
            doomed.extend(self.tasks.iter().filter(|t| t.parent == Some(p)).map(|t| t.id));
            i += 1;
        }
        let (gone, keep): (Vec<Task>, Vec<Task>) =
            std::mem::take(&mut self.tasks).into_iter().partition(|t| doomed.contains(&t.id));
        self.tasks = keep;
        gone
    }

    /// Makes `id` a sub-card of `parent`, or a main card with `None`.
    /// Nesting is one level deep: the target must be a main card, and a card that already
    /// has sub-cards cannot become one. Returns false when the move is not allowed.
    pub fn set_parent(&mut self, id: u64, parent: Option<u64>) -> bool {
        if let Some(p) = parent {
            let target_ok = p != id && self.tasks.iter().any(|t| t.id == p && t.parent.is_none());
            if !target_ok || self.has_children(id) {
                return false;
            }
        }
        match self.get_mut(id) {
            Some(t) => {
                t.parent = parent;
                true
            }
            None => false,
        }
    }

    pub fn has_children(&self, id: u64) -> bool {
        self.tasks.iter().any(|t| t.parent == Some(id))
    }

    /// Puts back what `delete` removed.
    pub fn restore(&mut self, tasks: Vec<Task>) {
        self.tasks.extend(tasks);
        self.tasks.sort_by_key(|t| t.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_at(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("tasks-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Store { path: dir.join("tasks.json"), ..Default::default() }
    }

    fn reload(s: &Store) -> Store {
        // SAFETY: tests touching TASKS_DATA run in one test to avoid races.
        unsafe { std::env::set_var("TASKS_DATA", &s.path) };
        Store::load()
    }

    #[test]
    fn persistence_cascade_and_corruption() {
        // Saved cards come back after a restart, with their sub-cards.
        let mut s = store_at("roundtrip");
        let a = s.add("Card".into(), "desc".into(), None);
        let b = s.add("Sub".into(), String::new(), Some(a));
        s.save();
        let l = reload(&s);
        assert_eq!(l.tasks.len(), 2);
        assert_eq!(l.tasks[1].parent, Some(a));
        assert!(l.next_id > b, "new ids never collide with saved ones");

        // Completing a card completes its open sub-cards; reopening leaves them done.
        let mut s = l;
        s.toggle(a);
        assert!(s.tasks.iter().all(|t| t.done));
        s.toggle(a);
        assert!(!s.get_mut(a).unwrap().done);
        assert!(s.get_mut(b).unwrap().done);

        // Deleting a card deletes its sub-cards; undo brings both back.
        let gone = s.delete(a);
        assert!(s.tasks.is_empty());
        s.restore(gone);
        assert_eq!(s.tasks.len(), 2);
        s.delete(a);

        // Moving: a main card becomes a sub-card, and back; nesting stays one level deep.
        let x = s.add("X".into(), String::new(), None);
        let y = s.add("Y".into(), String::new(), None);
        let z = s.add("Z".into(), String::new(), Some(y));
        assert!(s.set_parent(x, Some(y)));
        assert_eq!(s.get_mut(x).unwrap().parent, Some(y));
        assert!(!s.set_parent(y, Some(x)), "a card with sub-cards cannot become one");
        assert!(!s.set_parent(z, Some(x)), "a sub-card cannot be a parent");
        assert!(!s.set_parent(x, Some(x)));
        assert!(s.set_parent(x, None));
        assert_eq!(s.get_mut(x).unwrap().parent, None);
        assert!(s.set_parent(z, Some(x)), "a sub-card can move to another card");
        s.tasks.clear();

        // Manual order: insert before a card, at the end, and into another card's list.
        let a1 = s.add("A1".into(), String::new(), None);
        let a2 = s.add("A2".into(), String::new(), None);
        let a3 = s.add("A3".into(), String::new(), None);
        assert_eq!(s.ordered(None, false), vec![a3, a2, a1], "new cards go on top");
        assert!(s.move_to(a3, None, Some(a1)));
        assert_eq!(s.ordered(None, false), vec![a2, a3, a1]);
        assert!(s.move_to(a2, None, None));
        assert_eq!(s.ordered(None, false), vec![a3, a1, a2]);
        assert!(s.move_to(a2, Some(a1), None), "drop into a card");
        let b = s.add("B".into(), String::new(), Some(a1));
        assert!(s.move_to(b, Some(a1), Some(a2)));
        assert_eq!(s.ordered(Some(a1), false), vec![b, a2]);
        assert!(!s.move_to(a1, Some(a3), None), "a card with sub-cards stays a main card");
        s.tasks.clear();

        // An unreadable file is moved aside, never overwritten.
        fs::write(&s.path, b"{not json").unwrap();
        let l = reload(&s);
        assert!(l.tasks.is_empty());
        assert!(!l.path.exists());
        let aside = fs::read_dir(l.path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains("corrupt"));
        assert!(aside, "corrupt file kept next to the original");
    }
}
