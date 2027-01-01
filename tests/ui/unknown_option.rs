use clone_with::CloneWith;

#[derive(Clone, CloneWith)]
#[clone_with(nope)]
struct Thing {
    id: u32,
}

fn main() {}
