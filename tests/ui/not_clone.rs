use clone_with::CloneWith;

struct Handle;

#[derive(CloneWith)]
struct Holder {
    id: u32,
    handle: Handle,
}

fn main() {}
