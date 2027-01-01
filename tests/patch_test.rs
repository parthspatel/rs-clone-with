use clone_with::CloneWith;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Mutex;

/// A value that counts how many times it has been cloned.
#[derive(Debug)]
struct Counted {
    value: u32,
    clones: Rc<Cell<u32>>,
}

impl Counted {
    fn new(value: u32) -> (Self, Rc<Cell<u32>>) {
        let clones = Rc::new(Cell::new(0));
        (
            Counted {
                value,
                clones: clones.clone(),
            },
            clones,
        )
    }
}

impl Clone for Counted {
    fn clone(&self) -> Self {
        self.clones.set(self.clones.get() + 1);
        Counted {
            value: self.value,
            clones: self.clones.clone(),
        }
    }
}

#[derive(Debug, Clone, CloneWith)]
struct Three {
    a: Counted,
    b: Counted,
    c: Counted,
}

fn three() -> (Three, [Rc<Cell<u32>>; 3]) {
    let (a, ca) = Counted::new(1);
    let (b, cb) = Counted::new(2);
    let (c, cc) = Counted::new(3);
    (Three { a, b, c }, [ca, cb, cc])
}

#[test]
fn patch_changes_only_the_named_fields() {
    let (original, _) = three();
    let updated = original
        .with()
        .a(Counted::new(10).0)
        .c(Counted::new(30).0)
        .build();

    assert_eq!(
        (original.a.value, original.b.value, original.c.value),
        (1, 2, 3)
    );
    assert_eq!(
        (updated.a.value, updated.b.value, updated.c.value),
        (10, 2, 30)
    );
}

#[test]
fn patch_never_clones_a_replaced_field() {
    let (original, [ca, cb, cc]) = three();
    let _updated = original
        .with()
        .a(Counted::new(10).0)
        .b(Counted::new(20).0)
        .build();

    assert_eq!(ca.get(), 0, "`a` was replaced, so it must not be cloned");
    assert_eq!(cb.get(), 0, "`b` was replaced, so it must not be cloned");
    assert_eq!(cc.get(), 1, "`c` was kept, so it is cloned exactly once");
}

#[test]
fn chained_with_methods_clone_every_field_each_time() {
    // Documents the cost the patch builder avoids.
    let (original, [ca, cb, cc]) = three();
    let _updated = original
        .with_a(Counted::new(10).0)
        .with_b(Counted::new(20).0);

    // `a` is cloned once and thrown away, `b` is cloned twice and thrown away
    // once, and `c` is cloned twice. The patch builder would clone only `c`, once.
    assert_eq!((ca.get(), cb.get(), cc.get()), (1, 2, 2));
}

#[test]
fn empty_patch_is_a_plain_copy() {
    let (original, [ca, cb, cc]) = three();
    let copy = original.with().build();

    assert_eq!((copy.a.value, copy.b.value, copy.c.value), (1, 2, 3));
    assert_eq!((ca.get(), cb.get(), cc.get()), (1, 1, 1));
}

#[test]
fn setting_a_field_twice_keeps_the_last_value() {
    let (original, _) = three();
    let updated = original
        .with()
        .a(Counted::new(10).0)
        .a(Counted::new(11).0)
        .build();

    assert_eq!(updated.a.value, 11);
}

#[derive(Debug, Clone, PartialEq, CloneWith)]
struct Generic<'a, T, const N: usize>
where
    T: PartialEq,
{
    label: &'a str,
    items: [T; N],
    extra: Option<T>,
}

#[test]
fn generics_lifetimes_and_const_params() {
    let original = Generic {
        label: "one",
        items: [1u8, 2],
        extra: None,
    };

    let single = original.with_label("two");
    assert_eq!(single.label, "two");
    assert_eq!(single.items, [1, 2]);

    let patched = original.with().items([8, 9]).extra(Some(7)).build();
    assert_eq!(
        patched,
        Generic {
            label: "one",
            items: [8, 9],
            extra: Some(7),
        }
    );
}

#[derive(Debug, Clone, CloneWith)]
struct RawIdent {
    r#type: u32,
    r#match: String,
}

#[test]
fn raw_identifier_fields() {
    let original = RawIdent {
        r#type: 1,
        r#match: "a".to_string(),
    };

    let single = original.with_type(2);
    assert_eq!(single.r#type, 2);

    let patched = original.with().r#type(3).r#match("b".to_string()).build();
    assert_eq!((patched.r#type, patched.r#match.as_str()), (3, "b"));
}

mod visibility {
    use clone_with::CloneWith;

    #[derive(Debug, Clone, CloneWith)]
    pub struct Account {
        pub name: String,
        pub(crate) tier: u8,
        balance: u64,
    }

    impl Account {
        pub fn new(name: &str) -> Self {
            Account {
                name: name.to_string(),
                tier: 0,
                balance: 0,
            }
        }

        pub fn balance(&self) -> u64 {
            self.balance
        }

        /// Private setters are still usable inside the defining module.
        pub fn deposit(&self, amount: u64) -> Self {
            self.with().balance(self.balance + amount).build()
        }
    }
}

#[test]
fn setters_follow_field_visibility() {
    let account = visibility::Account::new("a");

    // `with_balance` and `.with().balance(..)` are private: see tests/ui/private_field.rs.
    let renamed = account.with_name("b".to_string()).with().tier(2).build();
    assert_eq!(
        (renamed.name.as_str(), renamed.tier, renamed.balance()),
        ("b", 2, 0)
    );
    assert_eq!(account.deposit(5).balance(), 5);
}

/// A field that is not `Clone`, with a hand-written `Clone` for the struct.
#[derive(Debug, CloneWith)]
#[clone_with(no_patch)]
struct ManualClone {
    id: u32,
    hits: Mutex<u32>,
}

impl Clone for ManualClone {
    fn clone(&self) -> Self {
        ManualClone {
            id: self.id,
            hits: Mutex::new(*self.hits.lock().unwrap()),
        }
    }
}

#[test]
fn no_patch_keeps_with_methods_for_non_clone_fields() {
    let original = ManualClone {
        id: 1,
        hits: Mutex::new(4),
    };
    let updated = original.with_id(2);

    assert_eq!(updated.id, 2);
    assert_eq!(*updated.hits.lock().unwrap(), 4);
}
