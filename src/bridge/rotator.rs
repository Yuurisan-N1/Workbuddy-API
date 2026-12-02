use crate::wb::cookies::Account;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rotation {
    Sticky,
    RoundRobin,
    Off,
}

impl Rotation {
    pub fn parse(raw: &str) -> Rotation {
        match raw {
            "round-robin" | "round_robin" => Rotation::RoundRobin,
            "off" => Rotation::Off,
            _ => Rotation::Sticky,
        }
    }
}

#[derive(Debug, Default)]
pub struct Rotator {
    pub counter: std::sync::atomic::AtomicU64,
}

impl Rotator {
    pub fn pick<'a>(
        &self,
        accounts: &'a [Account],
        rotation: Rotation,
        sticky_id: Option<&str>,
    ) -> Option<(&'a Account, Option<usize>)> {
        if accounts.is_empty() {
            return None;
        }
        match rotation {
            Rotation::Sticky => {
                if let Some(id) = sticky_id {
                    if let Some(index) = accounts.iter().position(|account| account.name == id) {
                        return Some((&accounts[index], Some(index)));
                    }
                }
                let index = self.next(accounts.len());
                Some((&accounts[index], Some(index)))
            }
            Rotation::RoundRobin => {
                let index = self.next(accounts.len());
                Some((&accounts[index], Some(index)))
            }
            Rotation::Off => Some((&accounts[0], Some(0))),
        }
    }

    fn next(&self, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        let value = self
            .counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        (value % len as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(name: &str) -> Account {
        Account {
            access_token: String::new(),
            refresh_token: String::new(),
            expires_at: 0,
            domain: String::new(),
            auth_file: None,
            name: name.to_string(),
            cookie: "a=b".to_string(),
            uid: String::new(),
        }
    }

    #[test]
    fn sticky_keeps_the_same_account() {
        let accounts = vec![account("one"), account("two")];
        let rotator = Rotator::default();
        let (first, idx) = rotator.pick(&accounts, Rotation::Sticky, None).unwrap();
        let (second, idx2) = rotator.pick(&accounts, Rotation::Sticky, Some(&first.name)).unwrap();
        assert_eq!(first.name, second.name);
        assert_eq!(idx, idx2);
    }

    #[test]
    fn round_robin_rotates() {
        let accounts = vec![account("one"), account("two")];
        let rotator = Rotator::default();
        let (a, _) = rotator.pick(&accounts, Rotation::RoundRobin, None).unwrap();
        let (b, _) = rotator.pick(&accounts, Rotation::RoundRobin, None).unwrap();
        assert_ne!(a.name, b.name);
    }

    #[test]
    fn off_picks_the_first_account() {
        let accounts = vec![account("one"), account("two")];
        let rotator = Rotator::default();
        let (a, _) = rotator.pick(&accounts, Rotation::Off, None).unwrap();
        assert_eq!(a.name, "one");
    }
}