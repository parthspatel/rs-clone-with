mod bank {
    use clone_with::CloneWith;

    #[derive(Clone, CloneWith)]
    pub struct Account {
        pub name: String,
        balance: u64,
    }

    impl Account {
        pub fn new() -> Self {
            Account { name: String::new(), balance: 0 }
        }

        pub fn balance(&self) -> u64 {
            self.balance
        }
    }
}

fn main() {
    let account = bank::Account::new();
    let _ = account.with_balance(1_000_000);
    let _ = account.with().balance(1_000_000).build();
    let _ = account.balance();
}
