//! Codex owns its transcripts. Opt-in text chats use separate local files.
mod local;
use super::{ASK_TIMEOUT, Answer, ThreadSelection, Workspace};
use crate::process::bounded_text;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
};
#[cfg(unix)]
use tempfile::NamedTempFile;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Provider {
    command: PathBuf,
    home: PathBuf,
    home_identity: (u64, u64),
}

impl Provider {
    fn local() -> Result<Self> {
        Self::resolve(
            &crate::provider::Cli::Codex.executable()?,
            &crate::isolated::codex_home()?,
        )
    }

    fn resolve(executable: &Path, home: &Path) -> Result<Self> {
        ensure!(
            executable.is_absolute() && home.is_absolute(),
            "Use absolute Codex paths"
        );
        let home = home.canonicalize().context("Cannot locate Codex home")?;
        Ok(Self {
            command: executable
                .canonicalize()
                .context("Cannot resolve Codex executable")?,
            home_identity: super::identity(&home)?,
            home,
        })
    }

    fn verify(&self) -> Result<()> {
        ensure!(
            self.command.canonicalize()? == self.command
                && self.home.canonicalize()? == self.home
                && super::identity(&self.home)? == self.home_identity,
            "Codex executable or home changed"
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    name: String,
    provider: Provider,
    workspace: Workspace,
    thread: String,
}

fn validate(name: &str) -> Result<()> {
    #[cfg(windows)]
    ensure!(
        !matches!(name, "aux" | "con" | "nul" | "prn")
            && !(name.len() == 4
                && (name.starts_with("com") || name.starts_with("lpt"))
                && name.as_bytes()[3].is_ascii_digit()),
        "Reserved Windows device name"
    );
    ensure!(
        (1..=64).contains(&name.len())
            && name.bytes().enumerate().all(|(i, c)| c.is_ascii_lowercase()
                || c.is_ascii_digit()
                || (i > 0 && matches!(c, b'-' | b'_'))),
        "Use 1–64 lowercase letters, digits, - or _ for a conversation name, starting with a letter or digit"
    );
    Ok(())
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

fn thread_id(events: &str) -> Result<String> {
    #[derive(Deserialize)]
    struct Event {
        r#type: String,
        thread_id: Option<String>,
    }
    let mut id = None;
    let mut completed = false;
    for line in events.lines() {
        // Deserialization errors can contain private fragments from the trace.
        let event: Event = serde_json::from_str(line)
            .ok()
            .context("Invalid Codex event")?;
        ensure!(!completed, "Unexpected event after Codex turn");
        ensure!(
            !matches!(
                event.r#type.as_str(),
                "turn.failed" | "error" | "turn.aborted"
            ),
            "Codex turn failed"
        );
        if event.r#type == "turn.completed" {
            ensure!(id.is_some(), "Missing Codex thread ID");
            completed = true;
        }
        if event.r#type == "thread.started" {
            ensure!(id.is_none(), "Multiple Codex threads returned");
            id = Some(
                event
                    .thread_id
                    .filter(|s| valid_id(s))
                    .context("Invalid Codex thread ID")?,
            );
        }
    }
    ensure!(completed, "Incomplete Codex turn");
    id.context("Missing Codex thread ID")
}

pub struct ConversationList {
    pub threads: BTreeMap<String, String>,
    pub skipped: bool,
}

struct Store {
    dir: PathBuf,
}

// A concurrently spawned process may still hold a duplicate descriptor
// between fork and exec. Closing our handle alone can leave the directory
// locked until that process closes its copy. Release our lock explicitly.
struct DirectoryLock(File);

impl Drop for DirectoryLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Store {
    fn local() -> Result<Self> {
        let dir = match env::var_os("FLOW_DATA_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => dirs::data_local_dir()
                .context("Cannot locate local data directory")?
                .join("aihqapp/flow"),
        };
        Self::open(dir)
    }

    fn open(dir: PathBuf) -> Result<Self> {
        ensure!(dir.is_absolute(), "FLOW_DATA_DIR must be absolute");
        #[cfg(windows)]
        crate::private_fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            let meta = dir.symlink_metadata()?;
            ensure!(
                meta.is_dir() && private(&meta),
                "Use a private Flow data directory with mode 0700"
            );
        }
        Ok(Self { dir })
    }

    fn read_private<T: serde::de::DeserializeOwned>(
        &self,
        name: &str,
        extension: &str,
        limit: u64,
    ) -> Result<Option<T>> {
        validate(name)?;
        let path = self.dir.join(format!("{name}.{extension}"));
        let opened = {
            #[cfg(windows)]
            {
                crate::private_fs::read(&path)
            }
            #[cfg(unix)]
            {
                File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(path)
            }
        };
        let file = match opened {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        #[cfg(unix)]
        {
            let meta = file.metadata()?;
            ensure!(
                meta.is_file() && meta.nlink() == 1 && private(&meta),
                "Unsafe conversation mapping"
            );
        }
        let text = bounded_text(file, limit)?;
        serde_json::from_str(&text)
            .ok()
            .map(Some)
            .context("Invalid conversation file")
    }

    fn read(&self, name: &str) -> Result<Option<Binding>> {
        let Some(binding) = self.read_private::<Binding>(name, "json", 32768)? else {
            return Ok(None);
        };
        ensure!(
            binding.name == name && valid_id(&binding.thread),
            "Invalid conversation mapping"
        );
        Ok(Some(binding))
    }

    fn lock(&self) -> Result<DirectoryLock> {
        // Hold a nonblocking lock through the provider call and commit, including
        // resume turns. Never queue another question behind a running turn.
        #[cfg(windows)]
        let lock = crate::private_fs::open_or_create(&self.dir.join(".conversations.lock"))?;
        #[cfg(unix)]
        let lock = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(&self.dir)?;
        lock.try_lock()
            .context("Conversation storage busy or unavailable. Try again")?;
        Ok(DirectoryLock(lock))
    }

    fn locked(
        &self,
        workspace: &Workspace,
        name: &str,
    ) -> Result<(DirectoryLock, Option<Binding>)> {
        let lock = self.lock()?;
        Ok((lock, self.binding(workspace, name)?))
    }

    fn binding(&self, workspace: &Workspace, name: &str) -> Result<Option<Binding>> {
        let binding = self.read(name)?;
        ensure!(
            self.dir
                .join(format!("{name}.chat"))
                .symlink_metadata()
                .is_err_and(|err| err.kind() == ErrorKind::NotFound),
            "That name belongs to a local conversation. Choose another name."
        );
        if let Some(saved) = &binding {
            ensure!(
                saved.workspace == *workspace,
                "Conversation belongs to another workspace. Select its original directory or choose another name"
            );
        }
        Ok(binding)
    }

    fn linked(&self, workspace: &Workspace, provider: &Provider, name: &str, thread: &str) -> bool {
        matches!(self.binding(workspace, name), Ok(Some(saved))
            if saved.provider == *provider && saved.thread == thread)
    }

    fn select(
        &self,
        workspace: &Workspace,
        name: &str,
        provider: &Provider,
    ) -> Result<Conversation> {
        let (lock, binding) = self.locked(workspace, name)?;
        ensure!(
            binding.as_ref().is_none_or(|b| b.provider == *provider),
            "Codex executable or home changed. Restore the original provider or choose another name"
        );
        Ok(Conversation {
            _lock: lock,
            path: self.dir.join(format!("{name}.json")),
            name: name.to_owned(),
            provider: provider.clone(),
            thread: binding.map(|b| b.thread),
        })
    }

    fn list(&self, workspace: &Workspace) -> Result<ConversationList> {
        workspace.verify()?;
        let mut threads = BTreeMap::new();
        let mut skipped = false;
        for item in fs::read_dir(&self.dir)? {
            let file = item?.file_name();
            if let Some(name) = file.to_str().and_then(|f| f.strip_suffix(".json")) {
                match self.read(name) {
                    Ok(Some(binding)) if binding.workspace == *workspace => {
                        threads.insert(binding.name, binding.thread);
                    }
                    Err(_) => skipped = true,
                    _ => {}
                }
            }
        }
        Ok(ConversationList { threads, skipped })
    }

    fn forget(&self, workspace: &Workspace, name: &str, expected: Option<&str>) -> Result<()> {
        let _lock = self.lock()?;
        // Git can take time. Check the reviewed link after the last subprocess.
        workspace.verify()?;
        let binding = self
            .binding(workspace, name)?
            .context("Unknown conversation")?;
        ensure!(
            expected.is_none_or(|id| id == binding.thread),
            "Conversation changed. Refresh the list and select the conversation again."
        );
        ensure!(!crate::interrupted(), "Cancelled");
        fs::remove_file(self.dir.join(format!("{name}.json")))?;
        Ok(())
    }
}

#[cfg(unix)]
fn private(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid takes no arguments and has no preconditions.
    meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0
}

pub(super) struct Conversation {
    _lock: DirectoryLock,
    path: PathBuf,
    name: String,
    provider: Provider,
    thread: Option<String>,
}

impl Conversation {
    pub(super) fn configure(&self, codex: &mut std::process::Command) -> Result<()> {
        self.provider.verify()?;
        codex.env("CODEX_HOME", &self.provider.home);
        if let Some(thread) = &self.thread {
            codex.args(["resume", thread]);
        }
        Ok(())
    }

    pub(super) fn finish(self, workspace: &Workspace, events: &str) -> Result<String> {
        ensure!(!crate::interrupted(), "Cancelled");
        self.provider.verify()?;
        let id = thread_id(events)?;
        if let Some(expected) = self.thread {
            ensure!(
                expected == id,
                "Codex did not resume the saved conversation. The local mapping is unchanged"
            );
            return Ok(id);
        }
        #[cfg(windows)]
        let mut temp = tempfile::Builder::new()
            .make_in(self.path.parent().unwrap(), crate::private_fs::create_new)?;
        #[cfg(unix)]
        let mut temp = NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(
            &mut temp,
            &Binding {
                name: self.name,
                workspace: workspace.clone(),
                provider: self.provider,
                thread: id.clone(),
            },
        )?;
        temp.as_file().sync_all()?;
        ensure!(!crate::interrupted(), "Cancelled");
        temp.persist_noclobber(self.path).map_err(|e| e.error)?;
        Ok(id)
    }
}

impl Workspace {
    pub(super) fn ask_in(
        &self,
        name: &str,
        question: &str,
        selection: ThreadSelection<'_>,
    ) -> Result<Answer> {
        let store = Store::local()?;
        let provider = Provider::local()?;
        let conversation = store.select(self, name, &provider)?;
        // The selected conversation owns the directory lock through finish.
        // A new name must still be free. A reviewed thread must still exist.
        let annotation = if let ThreadSelection::Reviewed {
            expected,
            annotation,
        } = selection
        {
            ensure!(
                conversation.thread.as_deref() == expected,
                "Conversation changed. Refresh the list and select the conversation again."
            );
            annotation
        } else {
            None
        };
        self.turn(
            &provider.command,
            &provider.home,
            question,
            ASK_TIMEOUT,
            Some(conversation),
            annotation,
        )
    }

    pub fn history(
        &self,
        name: &str,
        expected: &str,
        offset: usize,
    ) -> Result<super::history::Page> {
        let store = Store::local()?;
        if expected.starts_with(local::PREFIX) {
            return store.local_history(self, name, expected, offset);
        }
        let provider = Provider::local()?;
        let conversation = store.select(self, name, &provider)?;
        ensure!(
            conversation.thread.as_deref() == Some(expected),
            "Conversation changed. Refresh the list and select the conversation again."
        );
        self.verify()?;
        provider.verify()?;
        let page = super::history::Sessions::find(&provider.home, [expected])
            .and_then(|sessions| sessions.read(self.directory(), expected, offset))
            .context("Could not read this conversation from local Codex history.")?;
        self.verify()?;
        ensure!(
            Provider::local()? == provider,
            "Codex executable or home changed."
        );
        ensure!(
            store.linked(self, &provider, name, expected),
            "Conversation changed. Refresh the list and select the conversation again."
        );
        Ok(page)
    }

    pub fn conversations(&self) -> Result<ConversationList> {
        Store::local()?.list(self)
    }

    pub fn forget(&self, name: &str) -> Result<()> {
        Store::local()?.forget(self, name, None)
    }

    pub fn delete_conversation(&self, name: &str, expected: &str) -> Result<()> {
        if expected.starts_with(local::PREFIX) {
            return self.delete_local(name, expected);
        }
        // Only the Flow link is ours. Removing it never requires opening Codex.
        Store::local()?.forget(self, name, Some(expected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::ask::tests::provider;
    use crate::ask::tests::repo;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;
    use std::time::Duration;
    use tempfile::tempdir;

    #[cfg(windows)]
    fn fixture(dir: &Path) -> Result<Provider> {
        let executable = crate::ask::tests::native_provider(dir, "conversation")?;
        fs::create_dir(dir.join("home"))?;
        Provider::resolve(&executable, &dir.join("home"))
    }
    #[cfg(unix)]
    fn fixture(dir: &Path) -> Result<Provider> {
        let executable = provider(dir, FAKE)?;
        symlink(&executable, dir.join("codex"))?;
        fs::create_dir(dir.join("home"))?;
        Provider::resolve(&dir.join("codex"), &dir.join("home"))
    }

    #[cfg(unix)]
    const FAKE: &str = r#"
        test "$1 $2" = 'exec --json'
        shift 2
        test "$1" = --cd && test "$2" = "$(pwd -P)" && test "$3" = --output-last-message || exit 2
        answer=$4
        shift 4
        id=01930000-1111-7222-aaaa-deadbeef0000
        test "$(ls -ld "$(dirname "$answer")" | cut -c1-10)" = drwx------
        question=$(tail -n 1)
        case "$question" in
            failed|truncated) : ;;
            first-secret) test "$*" = '-' ;;
            again) test "$*" = "resume $id -" ;;
            missing) echo private >&2; exit 1 ;;
            mismatch) id=01930000-1111-7222-aaaa-deadbeef0001 ;;
            invalid) echo private; echo x > "$answer"; exit 0 ;;
            empty) exit 0 ;;
            timeout) sleep 20 ;;
            replace) mv .git .git-old; git init --quiet ;;
            *) exit 3 ;;
        esac
        printf '{"type":"thread.started","thread_id":"%s"}\n' "$id"
        echo '{"type":"item.completed","text":"private trace"}'
        printf private-answer > "$answer"
        case "$question" in
            failed) echo '{"type":"turn.failed"}' ;;
            truncated) exit 0 ;;
            *) echo '{"type":"turn.completed"}' ;;
        esac
    "#;

    fn ask(
        store: &Store,
        fake: &Provider,
        workspace: &Workspace,
        question: &str,
    ) -> Result<String> {
        let conversation = store.select(workspace, "review", fake)?;
        workspace
            .turn(
                &fake.command,
                &fake.home,
                question,
                if question == "timeout" {
                    Duration::from_millis(100)
                } else {
                    Duration::from_secs(5)
                },
                Some(conversation),
                None,
            )
            .map(|answer| answer.text)
    }

    #[test]
    fn separate_launches_resume_only_the_bound_checkout_and_directory() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let tmp = tempdir()?;
        let root = tmp.path().join("repo");
        repo(&root, "first")?;
        let subdir = root.join(".agents");
        let fake = fixture(tmp.path())?;
        let data = tmp.path().join("data");
        let initial = Workspace::open(&subdir)?;
        assert_eq!(
            ask(&Store::open(data.clone())?, &fake, &initial, "first-secret")?,
            "private-answer"
        );
        let mapping = data.join("review.json");
        let saved = fs::read_to_string(&mapping)?;
        assert!(
            !saved.contains("private-answer")
                && !saved.contains("private trace")
                && !saved.contains("first-secret")
        );
        #[cfg(windows)]
        crate::private_fs::read(&mapping)?;
        #[cfg(unix)]
        assert_eq!(mapping.metadata()?.mode() & 0o777, 0o600);
        let store = Store::open(data)?;
        let reopened = Workspace::open(&subdir)?;
        assert_eq!(ask(&store, &fake, &reopened, "again")?, "private-answer");
        assert_eq!(
            store.list(&reopened)?.threads.keys().collect::<Vec<_>>(),
            ["review"]
        );
        let other = tmp.path().join("other");
        repo(&other, "second")?;
        for wrong in [Workspace::open(&root)?, Workspace::open(&other)?] {
            assert!(store.list(&wrong)?.threads.is_empty());
            assert!(store.select(&wrong, "review", &fake).is_err());
            assert!(store.forget(&wrong, "review", None).is_err());
        }
        fs::rename(root.join(".git"), root.join("old-git"))?;
        repo(&root, "third")?;
        assert!(
            store
                .select(&Workspace::open(&subdir)?, "review", &fake)
                .is_err()
        );
        assert!(store.forget(&reopened, "review", None).is_err());
        assert_eq!(fs::read_to_string(mapping)?, saved);
        Ok(())
    }

    #[test]
    fn provider_resolution_rejects_drift_but_allows_workspace_cleanup() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let tmp = tempdir()?;
        let root = tmp.path().join("repo");
        repo(&root, "first")?;
        let workspace = Workspace::open(&root)?;
        let fake = fixture(tmp.path())?;
        let store = Store::open(tmp.path().join("data"))?;
        #[cfg(unix)]
        let path = tmp.path().join("codex");
        #[cfg(windows)]
        let path = fake.command.clone();
        let home = tmp.path().join("home");
        assert!(Provider::resolve(Path::new("./codex"), &home).is_err());
        assert_eq!(Provider::resolve(&path, &home)?.command, fake.command);
        ask(&store, &fake, &workspace, "first-secret")?;
        fs::rename(&fake.command, tmp.path().join("old"))?;
        #[cfg(unix)]
        provider(tmp.path(), FAKE)?;
        #[cfg(windows)]
        crate::ask::tests::native_provider(tmp.path(), "conversation")?;
        ask(
            &store,
            &Provider::resolve(&path, &home)?,
            &workspace,
            "again",
        )?;
        fs::rename(&home, tmp.path().join("old-home"))?;
        fs::create_dir(&home)?;
        assert!(fake.verify().is_err());
        assert!(
            store
                .select(&workspace, "review", &Provider::resolve(&path, &home)?)
                .is_err()
        );
        fs::remove_dir(&home)?;
        fs::rename(tmp.path().join("old-home"), &home)?;
        #[cfg(windows)]
        let path = tmp.path().join("old");
        #[cfg(unix)]
        fs::remove_file(tmp.path().join("codex"))?;
        #[cfg(unix)]
        symlink(tmp.path().join("old"), tmp.path().join("codex"))?;
        assert!(
            store
                .select(&workspace, "review", &Provider::resolve(&path, &home)?)
                .is_err()
        );
        fs::remove_dir(home)?;
        let broken = store.dir.join("broken.json");
        fs::write(&broken, "unreadable")?;
        #[cfg(unix)]
        fs::set_permissions(&broken, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        assert!(store.select(&workspace, "broken", &fake).is_err());
        assert_eq!(
            store.list(&workspace)?.threads.keys().collect::<Vec<_>>(),
            ["review"]
        );
        store.forget(&workspace, "review", None)?;
        assert!(store.list(&workspace)?.threads.is_empty());
        Ok(())
    }

    #[test]
    fn replacement_during_turn_never_binds_the_answer() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let tmp = tempdir()?;
        let root = tmp.path().join("repo");
        repo(&root, "original")?;
        let workspace = Workspace::open(&root)?;
        let fake = fixture(tmp.path())?;
        let store = Store::open(tmp.path().join("data"))?;
        let error = ask(&store, &fake, &workspace, "replace").unwrap_err();
        assert!(error.to_string().contains("Workspace changed"));
        assert_eq!(store.dir.read_dir()?.count(), usize::from(cfg!(windows)));
        Ok(())
    }

    #[test]
    fn releasing_a_turn_unlocks_even_with_a_duplicate_handle() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let tmp = tempdir()?;
        let root = tmp.path().join("repo");
        repo(&root, "first")?;
        let workspace = Workspace::open(&root)?;
        let store = Store::open(tmp.path().join("data"))?;
        let (guard, _) = store.locked(&workspace, "review")?;
        let duplicate = guard.0.try_clone()?;
        assert!(store.locked(&workspace, "review").is_err());
        drop(guard);
        let (_next, _) = store.locked(&workspace, "review")?;
        drop(duplicate);
        Ok(())
    }

    #[test]
    fn errors_release_lock_and_never_change_or_recreate_a_binding() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let tmp = tempdir()?;
        let root = tmp.path().join("repo");
        repo(&root, "first")?;
        let workspace = Workspace::open(&root)?;
        let fake = fixture(tmp.path())?;
        let store = Store::open(tmp.path().join("data"))?;
        for question in ["invalid", "empty", "timeout", "truncated", "failed"] {
            let error = ask(&store, &fake, &workspace, question).unwrap_err();
            assert!(!format!("{error:#}").contains("private"));
            assert_eq!(store.dir.read_dir()?.count(), usize::from(cfg!(windows)));
        }
        ask(&store, &fake, &workspace, "first-secret")?;
        let path = store.dir.join("review.json");
        let before = fs::read(&path)?;
        for question in ["missing", "mismatch", "invalid", "truncated", "failed"] {
            let error = ask(&store, &fake, &workspace, question).unwrap_err();
            assert!(!format!("{error:#}").contains("private"));
            assert_eq!(fs::read(&path)?, before);
        }
        let busy = store.select(&workspace, "review", &fake)?;
        assert!(store.select(&workspace, "review", &fake).is_err());
        assert!(store.forget(&workspace, "review", None).is_err());
        drop(busy);
        store.forget(&workspace, "review", None)?;
        assert_eq!(store.dir.read_dir()?.count(), usize::from(cfg!(windows)));
        assert!(store.forget(&workspace, "review", None).is_err());
        let pending = store.select(&workspace, "review", &fake)?;
        fs::write(&path, "competing write")?;
        let event =
            r#"{"type":"thread.started","thread_id":"01930000-1111-7222-aaaa-deadbeef0000"}"#;
        let events = format!("{event}\n{{\"type\":\"turn.completed\"}}");
        assert!(pending.finish(&workspace, &events).is_err());
        assert_eq!(fs::read_to_string(path)?, "competing write");
        assert_eq!(
            store.dir.read_dir()?.count(),
            1 + usize::from(cfg!(windows))
        );
        Ok(())
    }

    #[test]
    fn rejects_unsafe_names_symlinks_and_invalid_or_duplicate_ids() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let tmp = tempdir()?;
        let store = Store::open(tmp.path().join("data"))?;
        for name in ["", "../other", "A", "-bad", "a/b", "a\nb", &"z".repeat(65)] {
            assert!(store.read(name).is_err());
        }
        #[cfg(unix)]
        symlink(tmp.path().join("missing"), store.dir.join("bad.json"))?;
        #[cfg(windows)]
        {
            let target = tmp.path().join("target");
            fs::write(&target, "{}")?;
            fs::hard_link(&target, store.dir.join("bad.json"))?;
        }
        assert!(store.read("bad").is_err());
        assert!(Store::open(PathBuf::from("relative")).is_err());
        let valid =
            r#"{"type":"thread.started","thread_id":"01930000-1111-7222-aaaa-deadbeef0000"}"#;
        assert!(thread_id(&format!("{valid}\n{valid}")).is_err());
        assert!(thread_id(r#"{"type":"thread.started","thread_id":"--last"}"#).is_err());
        assert!(thread_id(r#"{"type":"turn.completed"}"#).is_err());
        Ok(())
    }
}
