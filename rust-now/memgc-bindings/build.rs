fn main() {
    uniffi::generate_scaffolding("./src/memgc.udl").unwrap();
}
