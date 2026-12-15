//! Build the standalone Rust launcher with Cargo, Android SDK 36 and JDK 17.
//! From rust-launcher: cargo run --locked --manifest-path tools/Cargo.toml -- [--abi x86_64] [--isolated] [--release]
mod adapters;
mod exports;
#[cfg(test)]
mod tests;

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;
const HELP: &str = "parem-apk [--abi arm64-v8a|armeabi-v7a|x86|x86_64] [--isolated] [--release]\n\
    Default: build all four ABIs. --isolated removes the Home role and all permissions.\n\
    --release disables Android debugging. All APKs use a local test key.";
const ABIS: [(&str, &str); 4] = [
    ("arm64-v8a", "aarch64-linux-android"),
    ("armeabi-v7a", "armv7-linux-androideabi"),
    ("x86", "i686-linux-android"),
    ("x86_64", "x86_64-linux-android"),
];

fn run(command: &mut Command) -> Result {
    let status = command.status().map_err(|error| {
        format!(
            "could not run {}: {error}",
            command.get_program().to_string_lossy()
        )
    })?;
    if !status.success() {
        return Err(format!(
            "{} exited with {status}",
            command.get_program().to_string_lossy()
        )
        .into());
    }
    Ok(())
}

struct Build {
    root: PathBuf,
    sdk: PathBuf,
    abis: Vec<(&'static str, &'static str)>,
    isolated: bool,
    release: bool,
}

impl Build {
    fn tool(&self, name: &str) -> Command {
        Command::new(self.sdk.join("build-tools/36.0.0").join(name))
    }

    fn platform(&self) -> PathBuf {
        self.sdk.join("platforms/android-36/android.jar")
    }

    fn ndk_bin(&self) -> PathBuf {
        self.sdk
            .join("ndk/29.0.14206865/toolchains/llvm/prebuilt/linux-x86_64/bin")
    }

    fn libraries(&self, stage: &Path) -> Result {
        let bin = self.ndk_bin();
        let target = self.root.join("target");
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(&self.root)
            .args(["build", "--locked", "--release", "--lib", "--target-dir"])
            .arg(&target);
        let cargo_home = env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cargo")
            });
        cargo.env(
            "CARGO_ENCODED_RUSTFLAGS",
            [
                format!("--remap-path-prefix={}=/cargo", cargo_home.display()),
                format!(
                    "--remap-path-prefix={}=/parem",
                    self.root.parent().unwrap().display()
                ),
                "-C".into(),
                "link-arg=-Wl,-soname,libparem_launcher.so,-z,max-page-size=16384".into(),
            ]
            .join("\x1f"),
        );
        for &(_, triple) in &self.abis {
            let name = triple.replace("armv7-", "armv7a-");
            let linker = bin.join(format!("{name}29-clang"));
            let key = triple.to_ascii_uppercase().replace('-', "_");
            cargo
                .env(format!("CARGO_TARGET_{key}_LINKER"), linker)
                .args(["--target", triple]);
        }
        run(&mut cargo)?;
        for &(abi, triple) in &self.abis {
            let folder = stage.join("lib").join(abi);
            fs::create_dir_all(&folder)?;
            let so = "libparem_launcher.so";
            fs::copy(
                target.join(triple).join("release").join(so),
                folder.join(so),
            )?;
        }
        Ok(())
    }

    fn dex(&self, stage: &Path) -> Result {
        let mut d8 = self.tool("d8");
        d8.args(["--release", "--min-api", "29", "--lib"])
            .arg(self.platform())
            .arg("--output")
            .arg(stage);
        let mut classes = vec![
            (adapters::APP, adapters::app()),
            (adapters::BACKUP, adapters::backup()),
            (adapters::ACTIVITY, adapters::activity()),
            (adapters::CHANGES, adapters::changes()),
            (adapters::TORCH, adapters::torch()),
            (adapters::HOME_ACTIONS, adapters::home_actions()),
            (adapters::LOCK_TARGET, adapters::lock_target()),
            (adapters::LISTENER, adapters::listener()),
            (adapters::ADAPTER, adapters::adapter()),
        ];
        if !self.isolated {
            classes.extend([
                (adapters::FAKE_HOME, adapters::fake_home()),
                (adapters::LOCK, adapters::lock()),
                (adapters::ADMIN, adapters::admin()),
                (adapters::QUIET, adapters::quiet()),
                (adapters::JOBS, adapters::jobs()),
            ]);
        }
        for (name, bytes) in classes {
            let path = stage.join(format!("{name}.class"));
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, bytes)?;
            d8.arg(path);
        }
        run(&mut d8)
    }

    fn resources(&self, stage: &Path) -> Result {
        // Only shared text, colors, locales and launcher icons. AndroidX
        // layouts, preference screens and the original manifest stay out.
        let source = self.root.join("../app/src/main/res");
        let res = stage.join("shared");
        for entry in fs::read_dir(&source)? {
            let dir = entry?.path();
            let name = dir.file_name().unwrap().to_string_lossy();
            if name.starts_with("values") && dir.join("strings.xml").is_file() {
                copy_resource(&source, &res, &format!("{name}/strings.xml"))?;
            } else if name.starts_with("mipmap-") {
                for file in fs::read_dir(&dir)? {
                    let file = file?.file_name();
                    if file.to_string_lossy().starts_with("ic_launcher") {
                        copy_resource(
                            &source,
                            &res,
                            &format!("{name}/{}", file.to_string_lossy()),
                        )?;
                    }
                }
            }
        }
        for file in [
            "values/colors.xml",
            "values/ic_launcher_background.xml",
            "drawable/ic_launcher_foreground.xml",
            "xml/locales_config.xml",
            "xml/backup_rules.xml",
            "xml/data_extraction_rules.xml",
        ] {
            copy_resource(&source, &res, file)?;
        }
        for (dir, archive) in [(res, "shared.zip"), (self.root.join("res"), "launcher.zip")] {
            run(self
                .tool("aapt2")
                .args(["compile", "--dir"])
                .arg(dir)
                .arg("-o")
                .arg(stage.join(archive)))?;
        }
        let manifest = fs::read_to_string(self.root.join("AndroidManifest.xml"))?;
        let text = if self.isolated {
            isolated_manifest(&manifest)?
        } else {
            manifest
        };
        fs::write(stage.join("AndroidManifest.xml"), text)?;
        let package = if self.isolated {
            "com.parem.launcher.rust.isolated"
        } else {
            "com.parem.launcher.rust"
        };
        let mut link = self.tool("aapt2");
        link.current_dir(stage)
            .args(["link", "--manifest", "AndroidManifest.xml"]);
        if !self.release {
            link.arg("--debug-mode");
        }
        run(link.arg("-I").arg(self.platform()).args([
            "--rename-manifest-package",
            package,
            "--rename-resources-package",
            package,
            "--auto-add-overlay",
            "-o",
            "unsigned.apk",
            "shared.zip",
            "-R",
            "launcher.zip",
        ]))
    }

    fn sign(&self, stage: &Path, out: &Path) -> Result {
        // Keep DEX and native libraries uncompressed. The platform maps the
        // libraries straight from the APK on both 4 KiB and 16 KiB devices.
        let mut jar = Command::new("jar");
        jar.current_dir(stage).args([
            "--update",
            "--file",
            "unsigned.apk",
            "--no-manifest",
            "--no-compress",
            "--date=2000-01-01T00:00:00Z",
            "classes.dex",
        ]);
        for &(abi, _) in &self.abis {
            jar.arg(format!("lib/{abi}/libparem_launcher.so"));
        }
        run(&mut jar)?;
        run(self.tool("zipalign").current_dir(stage).args([
            "-P",
            "16",
            "4",
            "unsigned.apk",
            "aligned.apk",
        ]))?;

        // This is a throwaway local debug signing identity, outside the
        // temporary staging tree so repeated installs use the same key.
        let key = out.join("debug.keystore");
        if !key.exists() {
            run(Command::new("keytool")
                .arg("-genkeypair")
                .arg("-keystore")
                .arg(&key)
                .args([
                    "-storepass",
                    "android",
                    "-keypass",
                    "android",
                    "-alias",
                    "androiddebugkey",
                    "-dname",
                    "CN=Android Debug,O=Android,C=US",
                    "-keyalg",
                    "RSA",
                    "-keysize",
                    "2048",
                    "-validity",
                    "10000",
                ]))?;
        }
        run(self
            .tool("apksigner")
            .current_dir(stage)
            .args(["sign", "--ks"])
            .arg(key)
            .args([
                "--ks-pass",
                "pass:android",
                "--ks-key-alias",
                "androiddebugkey",
                "--v4-signing-enabled",
                "false",
                "--out",
                "signed.apk",
                "aligned.apk",
            ]))?;
        run(self
            .tool("apksigner")
            .current_dir(stage)
            .args(["verify", "signed.apk"]))?;
        run(self
            .tool("zipalign")
            .current_dir(stage)
            .args(["-c", "-P", "16", "4", "signed.apk"]))?;
        let kind = if self.release { "release" } else { "debug" };
        let suffix = if self.isolated { "-isolated" } else { "" };
        let apk = out.join(format!("parem-rust{suffix}-{kind}.apk"));
        fs::rename(stage.join("signed.apk"), &apk)?;
        println!("{}", apk.display());
        Ok(())
    }

    fn package(&self, stage: &Path, out: &Path) -> Result {
        self.libraries(stage)?;
        self.dex(stage)?;
        self.verify_exports(stage)?;
        self.resources(stage)?;
        self.sign(stage, out)
    }
}

fn copy_resource(source: &Path, res: &Path, name: &str) -> Result {
    let dest = res.join(name);
    fs::create_dir_all(dest.parent().unwrap())?;
    fs::copy(source.join(name), dest)?;
    Ok(())
}

// The isolated build has exactly one LAUNCHER filter and no permissions.
// Fail closed if a later manifest edit puts a permission outside the markers.
fn isolated_manifest(source: &str) -> Result<String> {
    let mut result = String::new();
    let mut parts = source.split("<!-- home-only -->");
    result.push_str(parts.next().unwrap());
    for block in parts {
        let (_, rest) = block
            .split_once("<!-- end-home-only -->")
            .ok_or("unfinished home-only block")?;
        result.push_str(rest);
    }
    if result.contains("<uses-permission")
        || result.contains("<service")
        || result.contains("<receiver")
        || result.contains("<provider")
        || result.matches("<activity").count() != 1
        || result.contains("android.intent.category.HOME")
        || result.contains("android.intent.category.DEFAULT")
        || result.matches("<intent-filter").count() != 1
        || !result.contains("android.intent.category.LAUNCHER")
    {
        return Err(
            "isolated manifest contains a permission or an unexpected intent filter".into(),
        );
    }
    Ok(result.replace(
        r#"android:allowBackup="true""#,
        r#"android:allowBackup="false""#,
    ))
}

fn main() -> Result {
    let mut args = env::args().skip(1);
    let mut isolated = false;
    let mut release = false;
    let mut abis = ABIS.to_vec();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--abi" => {
                let name = args.next().ok_or(HELP)?;
                abis.retain(|&(abi, _)| abi == name);
                if abis.is_empty() {
                    return Err(HELP.into());
                }
            }
            "--isolated" => isolated = true,
            "--release" => release = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            _ => return Err(HELP.into()),
        }
    }
    let sdk = env::var_os("ANDROID_HOME")
        .or_else(|| env::var_os("ANDROID_SDK_ROOT"))
        .ok_or("set ANDROID_HOME to the Android SDK")?;
    let build = Build {
        root: Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .into(),
        sdk: fs::canonicalize(sdk)?,
        abis,
        isolated,
        release,
    };
    let out = build.root.join("target/apk");
    let stage = out.join(format!("work-{}", process::id()));
    fs::create_dir_all(&out)?;
    fs::create_dir(&stage)?;
    let result = build.package(&stage, &out);
    fs::remove_dir_all(&stage)?;
    result
}
