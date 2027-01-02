use crate::git_ui::gh_accounts::Gh;
use crate::spaces::{Space, space_of};
use crate::util::run_login;
use git::github::{self, Login};
use git::triage::{Found, SEARCHES, read, search_argv};

/// A machine `gh` runs on, and a folder there to run it in.
#[derive(Clone, Debug)]
pub(super) struct Machine {
    space: Space,
    dir: String,
}

/// This Mac, then each host once, at the first of `projects` on it.
pub(super) fn machines(projects: Vec<String>) -> Vec<Machine> {
    let mut all = vec![Machine { space: Space::Local, dir: "/".into() }];
    for dir in projects {
        let space = space_of(&dir);
        if all.iter().all(|m| m.space != space) {
            all.push(Machine { space, dir });
        }
    }
    all
}

/// An account and where to act as it: on the first machine that could just sign in to it, else the first that has it.
#[derive(Clone)]
pub(super) struct Account {
    pub(super) login: String,
    pub(super) gh: Gh,
    pub(super) dir: String,
    pub(super) machines: Vec<Space>,
    /// The machine it acts on isn't connected, so only what was last read there shows.
    pub(super) away: bool,
}

/// A machine with no account to read, and why.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Absent {
    pub(super) machine: Space,
    pub(super) installed: bool,
}

pub(super) struct Loaded {
    pub(super) accounts: Vec<Account>,
    pub(super) absent: Vec<Absent>,
    pub(super) found: Vec<(String, Result<Found, String>)>,
    /// The hosts whose `gh` didn't answer, most likely as they aren't connected.
    pub(super) silent: Vec<String>,
}

impl Loaded {
    /// Keeps each account of `before` that acts on a host which didn't answer now, as one that couldn't be read.
    pub(super) fn keep(&mut self, before: &[Account]) {
        for account in before.iter().filter(|a| hosts::split(&a.dir).0.is_some_and(|host| self.silent.iter().any(|s| s == host))) {
            if self.accounts.iter().all(|a| a.login != account.login) {
                self.found.push((account.login.clone(), Err("Its machine isn't connected.".into())));
                self.accounts.push(Account { away: true, ..account.clone() });
            }
        }
    }
}

/// What a machine's `gh` told: whether it is installed, and the accounts it keeps.
struct Told {
    machine: Machine,
    installed: bool,
    logins: Vec<Login>,
}

/// Each login once with every machine it's on, in the order the machines list them, and the machines with none. One `gh` couldn't sign in
/// to stays, as it may only have been offline; its search tells.
fn accounts(told: &[Told], gh: &Gh) -> (Vec<Account>, Vec<Absent>) {
    let mut logins: Vec<(&Machine, &Login)> = told.iter().flat_map(|t| t.logins.iter().map(|l| (&t.machine, l))).collect();
    logins.sort_by_key(|(_, login)| login.failed);
    let mut all: Vec<Account> = Vec::new();
    for (machine, Login { name, .. }) in logins {
        match all.iter_mut().find(|a| a.login == *name) {
            Some(known) => known.machines.push(machine.space.clone()),
            None => {
                all.push(Account { login: name.clone(), gh: gh.acting(name), dir: machine.dir.clone(), machines: vec![machine.space.clone()], away: false })
            }
        }
    }
    // This Mac's missing CLI is worth saying; a host may well do without.
    let absent = told.iter().filter(|t| t.logins.is_empty() && (t.installed || t.machine.space == Space::Local));
    (all, absent.map(|t| Absent { machine: t.machine.space.clone(), installed: t.installed }).collect())
}

fn search(account: &Account, repos: &[String]) -> Result<Found, String> {
    if repos.is_empty() {
        return Ok(Found::default());
    }
    let answers: Vec<Result<String, String>> = std::thread::scope(|s| {
        let runs = SEARCHES.map(|q| s.spawn(move || account.gh.run(&search_argv(q, repos), &account.dir, "")));
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("The search stopped.".into()))).collect()
    });
    let [involved, asked, closed] = answers.try_into().expect("one answer per search");
    read(&account.login, [&involved?, &asked?, &closed?]).ok_or_else(|| "GitHub's answer couldn't be read.".to_string())
}

/// Asks every machine who is signed in, then GitHub what each of them has. Blocks on `gh`, so only off the UI thread.
pub(super) fn load(machines: Vec<Machine>, gh: &Gh, repos: &[String]) -> Loaded {
    let told: Vec<Told> = std::thread::scope(|s| {
        let runs: Vec<_> = machines
            .into_iter()
            .map(|machine| {
                s.spawn(move || {
                    let installed = run_login(github::VERSION, &machine.dir, "").is_ok();
                    let logins = github::logins(&run_login(github::AUTH, &machine.dir, ""));
                    Told { machine, installed, logins }
                })
            })
            .collect();
        runs.into_iter().filter_map(|r| r.join().ok()).collect()
    });
    let silent = told.iter().filter(|t| !t.installed).filter_map(|t| t.machine.space.host().map(str::to_string)).collect();
    let (accounts, absent) = accounts(&told, gh);
    let found = std::thread::scope(|s| {
        let runs: Vec<_> = accounts.iter().map(|a| (a.login.clone(), s.spawn(move || search(a, repos)))).collect();
        runs.into_iter().map(|(login, r)| (login, r.join().unwrap_or_else(|_| Err("The search stopped.".into())))).collect()
    });
    Loaded { accounts, absent, found, silent }
}

#[cfg(test)]
mod tests {
    use super::{Absent, Loaded, Machine, Told, accounts, machines};
    use crate::git_ui::gh_accounts::GhAccounts;
    use crate::spaces::{Space, space_of};
    use crate::triage::Side;
    use git::github::Login;

    fn host(id: &str) -> Space {
        Space::Host(id.into())
    }

    fn told(dir: &str, logins: &[&str]) -> Told {
        let logins = logins.iter().enumerate().map(|(i, l)| Login { name: l.to_string(), active: i == 0, failed: false }).collect();
        Told { machine: Machine { space: space_of(dir), dir: dir.into() }, installed: true, logins }
    }

    #[test]
    fn each_host_is_asked_once_from_its_first_project() {
        let projects = ["/code/app", "//vps/a", "//vps/b", "//box/c"].map(String::from).to_vec();
        let got: Vec<_> = machines(projects).into_iter().map(|m| (m.space, m.dir)).collect();
        assert_eq!(got, [(Space::Local, "/".into()), (host("vps"), "//vps/a".into()), (host("box"), "//box/c".into())]);
    }

    #[test]
    fn an_account_on_two_machines_shows_once_and_acts_from_the_first() {
        let told = [told("/", &["me", "work"]), told("//vps/app", &["work", "bot"])];
        let (all, absent) = accounts(&told, &GhAccounts::default().gh(None));
        let got: Vec<_> = all.iter().map(|a| (a.login.as_str(), a.dir.as_str(), a.machines.as_slice())).collect();
        assert_eq!(got, [("me", "/", &[Space::Local][..]), ("work", "/", &[Space::Local, host("vps")]), ("bot", "//vps/app", &[host("vps")])]);
        assert!(absent.is_empty());
        assert_eq!(all[1].gh.account(), Some("work"));
    }

    #[test]
    fn a_machine_signed_out_is_named_and_a_host_without_gh_isnt() {
        let missing = |dir: &str| Told { installed: false, ..told(dir, &[]) };
        let told = [missing("/"), told("//vps/a", &[]), missing("//box/a")];
        let absent = accounts(&told, &GhAccounts::default().gh(None)).1;
        assert_eq!(absent, [Absent { machine: Space::Local, installed: false }, Absent { machine: host("vps"), installed: true }]);
        let mut side = Side::default();
        assert_eq!(side.machine_name(&absent[1].machine), "vps");
        side.machine_names.insert(host("vps"), "Staging".into());
        assert_eq!(side.machine_name(&absent[1].machine), "Staging");
    }

    #[test]
    fn an_account_gh_cant_sign_in_to_stays_and_acts_from_a_machine_where_it_can() {
        let failed = |mut told: Told, name: &str| {
            told.logins.iter_mut().filter(|l| l.name == name).for_each(|l| l.failed = true);
            told
        };
        let told = [failed(told("/", &["work", "me"]), "work"), told("//vps/app", &["work"]), failed(told("//box/a", &["bot"]), "bot")];
        let (all, absent) = accounts(&told, &GhAccounts::default().gh(None));
        let got: Vec<_> = all.iter().map(|a| (a.login.as_str(), a.dir.as_str(), a.machines.as_slice())).collect();
        assert_eq!(got, [("me", "/", &[Space::Local][..]), ("work", "//vps/app", &[host("vps"), Space::Local]), ("bot", "//box/a", &[host("box")])]);
        assert!(absent.is_empty());
    }

    #[test]
    fn an_account_on_a_host_that_left_stays_until_the_host_is_asked_or_removed() {
        let read = |told: &[Told]| accounts(told, &GhAccounts::default().gh(None)).0;
        let before = read(&[told("/", &["me"]), told("//vps/app", &["bot", "me"]), told("//box/a", &["old"])]);
        let kept = |now: &[Told]| {
            let mut loaded = Loaded { accounts: read(now), absent: vec![], found: vec![], silent: vec!["vps".into()] };
            loaded.keep(&before);
            let unread = loaded.found.iter().filter(|(_, f)| f.is_err()).count();
            (loaded.accounts.into_iter().map(|a| (a.login, a.away)).collect::<Vec<_>>(), unread)
        };
        assert_eq!(kept(&[told("/", &["me"])]), (vec![("me".into(), false), ("bot".into(), true)], 1));
        assert_eq!(kept(&[told("/", &["bot"])]), (vec![("bot".into(), false)], 0));
    }

    #[test]
    fn a_shared_account_uses_current_names_on_local_ssh_and_cloud_machines() {
        let told = [told("/", &["work"]), told("//devbox/app", &["work"]), told("//cloud-1/app", &["work"])];
        let (all, _) = accounts(&told, &GhAccounts::default().gh(None));
        let [account] = all.as_slice() else { panic!("expected one shared account") };
        let local_default = i18n::t(channel::this_machine!());
        let defaults = [(Space::Local, local_default.into()), (host("devbox"), "Dev box".into()), (host("cloud-1"), "Cloud builder".into())];
        let mut side = Side { machine_names: defaults.clone().into(), ..Side::default() };
        let default_labels = format!("{local_default}, Dev box, Cloud builder");
        assert_eq!(side.machine_labels(&account.machines), default_labels);

        side.machine_names.extend([(Space::Local, "Studio".into()), (host("devbox"), "Build".into()), (host("cloud-1"), "Build".into())]);
        assert_eq!(side.machine_labels(&account.machines), "Studio, Build, Build");
        side.machine_names.insert(host("cloud-1"), "Cloud CI".into());
        assert_eq!(side.machine_labels(&account.machines), "Studio, Build, Cloud CI");

        side.machine_names = defaults.into();
        assert_eq!(side.machine_labels(&account.machines), default_labels);
        assert_eq!(account.dir, "/");
        assert_eq!(account.gh.account(), Some("work"));
    }

    #[test]
    fn offline_ssh_and_cloud_accounts_keep_their_identity_when_names_change() {
        let told = [told("//devbox/app", &["ssh-bot"]), told("//cloud-1/app", &["cloud-bot"])];
        let (before, _) = accounts(&told, &GhAccounts::default().gh(None));
        let mut loaded = Loaded { accounts: vec![], absent: vec![], found: vec![], silent: vec!["devbox".into(), "cloud-1".into()] };
        loaded.keep(&before);

        assert_eq!(loaded.accounts.len(), 2);
        let mut side = Side::default();
        for (account, (id, renamed, default)) in
            loaded.accounts.iter().zip([("devbox", "Offline dev", "Dev box"), ("cloud-1", "Offline cloud", "Cloud builder")])
        {
            assert!(account.away);
            assert_eq!(account.machines, [host(id)]);
            assert_eq!(account.dir, format!("//{id}/app"));
            side.machine_names.insert(host(id), renamed.into());
            assert_eq!(side.machine_name(&account.machines[0]), renamed);
            side.machine_names.insert(host(id), default.into());
            assert_eq!(side.machine_name(&account.machines[0]), default);
        }
    }
}
