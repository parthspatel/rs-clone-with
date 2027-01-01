# Rust Clone With

## Description

A rust procedural macro that allows you to clone a struct with a subset of its fields.

For a struct with named fields it generates:

- `with_{field_name}(&self, value)` for each field: a clone with that one field changed.
- `with()`: a lazy patch builder for changing several fields in one pass.

## Configuration

```toml
[dependencies]
clone_with = "0.2.0"
```

## Usage

```rust
use clone_with::CloneWith;

#[derive(Debug, Clone, CloneWith)]
struct MyStruct {
    id: u32,
    name: String,
    has_a_pet: bool,
}

fn main() {
    let original = MyStruct {
        id: 0,
        name: "".to_string(),
        has_a_pet: false,
    };

    // Change one field.
    let renamed = original.with_name("John Smith".to_string());

    // Change several fields in one pass.
    let updated = original
        .with()
        .id(42)
        .name("John Smith".to_string())
        .build();

    assert_eq!(original.id, 0);
    assert_eq!(renamed.name, "John Smith");
    assert_eq!(updated.id, 42);
    assert_eq!(updated.has_a_pet, false);
}
```

## Changing several fields: `with()`

Chaining `with_*` calls works, but each call clones the whole struct, including
the field it is about to overwrite:

```rust
// Two full clones; the old `id` and `name` are cloned and then dropped.
let updated = original.with_id(42).with_name("John Smith".to_string());
```

`with()` returns a `MyStructPatch` that only records the new values. `build()`
then creates the result in one pass: a field you replaced is never cloned, and
every other field is cloned exactly once.

```rust
// `id` and `name` are not cloned at all; `has_a_pet` is cloned once.
let updated = original.with().id(42).name("John Smith".to_string()).build();
```

The two styles differ in what they require:

| | `with_field(value)` | `with()...build()` |
|---|---|---|
| Requires | the struct to be `Clone` | every field type to be `Clone` |
| Calls a hand-written `Clone` impl on the struct | yes | no, it clones field by field |

## Visibility

Each setter has the same visibility as its field. A private field gets a private
`with_field` and a private patch setter, so it cannot be changed from outside
its module.

## Options

`#[clone_with(no_patch)]` on the struct turns the patch builder off and keeps
only the `with_*` methods. Use it when:

- a field is not `Clone` and the struct has a hand-written `Clone` impl, or
- `with`, `build` (as a field name) or `MyStructPatch` clashes with your own items.

```rust
#[derive(CloneWith)]
#[clone_with(no_patch)]
struct Counter {
    id: u32,
    hits: std::sync::Mutex<u32>,
}
```

## Generated code

For `MyStruct` above, the macro generates code equivalent to:

```rust
impl MyStruct {
    #[must_use]
    fn with_id(&self, value: u32) -> Self
    where
        Self: Clone,
    {
        let mut new = self.clone();
        new.id = value;
        new
    }

    // ... with_name, with_has_a_pet

    fn with(&self) -> MyStructPatch<'_> {
        MyStructPatch { base: self, id: None, name: None, has_a_pet: None }
    }
}

#[must_use]
struct MyStructPatch<'a> {
    base: &'a MyStruct,
    id: Option<u32>,
    name: Option<String>,
    has_a_pet: Option<bool>,
}

impl<'a> MyStructPatch<'a> {
    fn id(mut self, value: u32) -> Self {
        self.id = Some(value);
        self
    }

    // ... name, has_a_pet

    #[must_use]
    fn build(self) -> MyStruct {
        MyStruct {
            id: match self.id {
                Some(value) => value,
                None => self.base.id.clone(),
            },
            // ... name, has_a_pet
        }
    }
}
```

Generic parameters, lifetimes, `where` clauses and raw identifiers
(`r#type` becomes `with_type`) are supported. Enums, unions and tuple structs
are rejected with a compile error.

## Changes in 0.2.0

- Added the `with()` patch builder and `#[clone_with(no_patch)]`.
- Setters now follow field visibility. In 0.1.0 they were always `pub`, so code
  that used `with_*` on a private field from another module no longer compiles.
- Structs with generics, lifetimes or raw-identifier fields now work.
- Deriving on an enum, union or tuple struct is now a compile error instead of
  silently generating nothing.
- Generated methods are `#[must_use]`.
