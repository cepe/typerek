//! A release binary contains the frontend, so it must have been built first.

use std::{env, path::Path};

const FRONTEND: &str = "../frontend/dist";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // Other builds read the files when they need them, if there are any.
    if env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo::rerun-if-changed={FRONTEND}");
        assert!(
            Path::new(FRONTEND).join("index.html").exists(),
            "build the frontend first: npm run build in frontend/"
        );
    }
}
