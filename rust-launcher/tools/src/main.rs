//! Build the standalone Rust launcher with Cargo, Android SDK 36 and JDK 17.
//! From rust-launcher: cargo run --locked --manifest-path tools/Cargo.toml -- [--abi x86_64] [--full | --isolated] [--release]
mod adapters;
mod exports;
#[path = "../../src/drawer/routes.rs"]
mod routes;
#[cfg(test)]
mod tests;

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;
const HELP: &str = "parem-apk [--abi arm64-v8a|armeabi-v7a|x86|x86_64] [--full | --isolated] [--release]\n\
    Default: Play on all four ABIs. --full adds on-device grayscale setup.\n\
    --isolated removes the Home role and all permissions.\n\
    --release disables Android debugging. All standalone APKs use a local test key.\n\
    --gradle-inputs [--full] generates inputs for the optional Android Gradle module.";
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Edition {
    Play,
    Full,
    Isolated,
}

impl Edition {
    fn select(full: bool, isolated: bool) -> Result<Self> {
        match (full, isolated) {
            (false, false) => Ok(Self::Play),
            (true, false) => Ok(Self::Full),
            (false, true) => Ok(Self::Isolated),
            (true, true) => Err("--full and --isolated cannot be combined".into()),
        }
    }

    fn apk_name(self, release: bool) -> String {
        let kind = if release { "release" } else { "debug" };
        let suffix = match self {
            Self::Play => "",
            Self::Full => "-full",
            Self::Isolated => "-isolated",
        };
        format!("parem-rust{suffix}-{kind}.apk")
    }
}

struct Build {
    root: PathBuf,
    sdk: PathBuf,
    abis: Vec<(&'static str, &'static str)>,
    edition: Edition,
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
        // The two feature sets produce the same library filename. Separate
        // their outputs so concurrent Play and Full builds cannot swap them.
        let mut target = self.root.join("target");
        let mut cargo = Command::new("cargo");
        cargo.arg("build").arg("--no-default-features");
        if self.edition == Edition::Full {
            target.push("full");
            cargo.args(["--features", "full"]);
        }
        cargo
            .current_dir(&self.root)
            .args(["--locked", "--release", "--lib", "--target-dir"])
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
                .env(format!("CARGO_TARGET_{key}_LINKER"), &linker)
                .env(format!("CC_{}", key.to_ascii_lowercase()), &linker)
                .env(
                    format!("AR_{}", key.to_ascii_lowercase()),
                    bin.join("llvm-ar"),
                )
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
            (adapters::WIDGET_HOST, adapters::widget_host()),
            (adapters::WIDGET_VIEW, adapters::widget_view()),
            (adapters::WATCH, adapters::watch()),
            (
                adapters::CLOCK,
                adapters::activity_receiver(adapters::CLOCK),
            ),
            (adapters::CLOCK_FORMAT, adapters::clock_format()),
            (adapters::TORCH, adapters::torch()),
            (adapters::HOME_ACTIONS, adapters::home_actions()),
            (
                adapters::LOCK_TARGET,
                adapters::accessibility_delegate(adapters::LOCK_TARGET),
            ),
            (
                adapters::SWITCH_ROW,
                adapters::accessibility_delegate(adapters::SWITCH_ROW),
            ),
            (adapters::LISTENER, adapters::listener()),
            (adapters::ADAPTER, adapters::adapter()),
        ];
        if self.edition != Edition::Isolated {
            classes.extend([
                (
                    adapters::PROFILES,
                    adapters::activity_receiver(adapters::PROFILES),
                ),
                (adapters::FAKE_HOME, adapters::fake_home()),
                (adapters::LOCK, adapters::lock()),
                (adapters::ADMIN, adapters::admin()),
                (adapters::QUIET, adapters::quiet()),
                (adapters::JOBS, adapters::jobs()),
            ]);
        }
        if self.edition == Edition::Full {
            classes.push((adapters::PAIRING, adapters::pairing()));
            classes.push((adapters::LOCAL_SERVICES, adapters::local_services()));
        }
        for (name, bytes) in classes {
            let path = stage.join(format!("{name}.class"));
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, bytes)?;
            d8.arg(path);
        }
        run(&mut d8)
    }

    fn shared_resources(&self, stage: &Path) -> Result<PathBuf> {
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
        fs::write(res.join("values/drawer_labels.xml"), drawer_labels())?;
        Ok(res)
    }

    fn resources(&self, stage: &Path) -> Result {
        let res = self.shared_resources(stage)?;
        let mut inputs = vec![(res, "shared.zip"), (self.root.join("res"), "launcher.zip")];
        if self.edition == Edition::Full {
            inputs.push((self.root.join("../app/src/full/res"), "full.zip"));
        }
        for (dir, archive) in &inputs {
            run(self
                .tool("aapt2")
                .args(["compile", "--dir"])
                .arg(dir)
                .arg("-o")
                .arg(stage.join(archive)))?;
        }
        let manifest = fs::read_to_string(self.root.join("AndroidManifest.xml"))?;
        let text = manifest_for(&manifest, self.edition)?;
        fs::write(stage.join("AndroidManifest.xml"), text)?;
        let package = if self.edition == Edition::Isolated {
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
        link.arg("-I").arg(self.platform()).args([
            "--rename-manifest-package",
            package,
            "--rename-resources-package",
            package,
            "--auto-add-overlay",
            "-o",
            "unsigned.apk",
            "shared.zip",
        ]);
        // Later Android resource overlays take priority, including localized
        // overrides of the shared Play labels in app/src/full/res.
        for (_, archive) in &inputs[1..] {
            link.arg("-R").arg(archive);
        }
        run(&mut link)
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
            // Concurrent first builds may both reach keytool. Publish a
            // complete identity atomically and reuse whichever won.
            let fresh = stage.join("debug.keystore");
            run(Command::new("keytool")
                .arg("-genkeypair")
                .arg("-keystore")
                .arg(&fresh)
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
            if let Err(e) = fs::hard_link(fresh, &key)
                && e.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.into());
            }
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
        let apk = out.join(self.edition.apk_name(self.release));
        fs::rename(stage.join("signed.apk"), &apk)?;
        println!("{}", apk.display());
        Ok(())
    }

    // The optional Gradle module uses Android's package/bundle pipeline and
    // the existing application identity. Only these generated classes and the
    // matching native binaries go into its runtime classpath and jniLibs.
    fn gradle_inputs(&self) -> Result {
        let variant = match self.edition {
            Edition::Play => "play",
            Edition::Full => "full",
            Edition::Isolated => return Err(HELP.into()),
        };
        let stage = self.root.join("build/generated/launcher").join(variant);
        fs::create_dir_all(&stage)?;
        self.libraries(&stage)?;
        self.dex(&stage)?;
        self.verify_exports(&stage)?;
        let shared = self.shared_resources(&stage)?;
        // The channel source set overrides the standalone .rust filter.
        // Match the exact click-only scope declared by the shipping app.
        copy_resource(
            &self.root.join("../app/src/main/res"),
            &shared,
            "xml/accessibility_service_config.xml",
        )?;
        let manifest = fs::read_to_string(self.root.join("AndroidManifest.xml"))?;
        fs::write(
            stage.join("AndroidManifest.xml"),
            gradle_manifest(&manifest, self.edition)?,
        )?;
        run(Command::new("jar").current_dir(&stage).args([
            "--create",
            "--file",
            "adapters.jar",
            "--no-manifest",
            "--date=2000-01-01T00:00:00Z",
            "com",
        ]))?;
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

fn drawer_labels() -> String {
    let mut xml = format!(
        "<resources><string-array name=\"{}\" translatable=\"false\">",
        routes::ARRAY
    );
    for key in routes::keys() {
        xml.push_str(&format!("<item>@string/{key}</item>"));
    }
    xml.push_str("</string-array></resources>");
    xml
}

fn copy_resource(source: &Path, res: &Path, name: &str) -> Result {
    let dest = res.join(name);
    fs::create_dir_all(dest.parent().unwrap())?;
    fs::copy(source.join(name), dest)?;
    Ok(())
}

fn remove_sections(source: &str, name: &str) -> Result<String> {
    let start = format!("<!-- {name} -->");
    let end = format!("<!-- end-{name} -->");
    let mut parts = source.split(&start);
    let mut result = parts.next().unwrap().to_owned();
    for block in parts {
        let (_, rest) = block
            .split_once(&end)
            .ok_or_else(|| format!("unfinished {name} block"))?;
        result.push_str(rest);
    }
    if result.contains(&end) {
        return Err(format!("unmatched end-{name} marker").into());
    }
    Ok(result)
}

fn manifest_for(source: &str, edition: Edition) -> Result<String> {
    if edition == Edition::Full {
        return Ok(source.to_owned());
    }
    let result = remove_sections(source, "full-only")?;
    if result.contains("android.permission.POST_NOTIFICATIONS")
        || result.contains("GrayscalePairing")
    {
        return Err("Full-only notification permission or receiver in a Play build".into());
    }
    if edition == Edition::Play {
        return Ok(result);
    }
    // Fail closed on any permissions or activity filters outside the markers.
    let result = remove_sections(&result, "home-only")?;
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

/// Gradle supplies the package, version and SDK levels for update builds.
fn gradle_manifest(source: &str, edition: Edition) -> Result<String> {
    let source = manifest_for(source, edition)?;
    let (_, body) = source
        .split_once("<uses-sdk")
        .ok_or("missing SDK declaration")?;
    let (_, body) = body.split_once("/>").ok_or("malformed SDK declaration")?;
    let body = body.replace("@string/rust_app_name", "@string/app_name");
    Ok(format!(
        r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android">{body}"#
    ))
}

fn main() -> Result {
    let mut args = env::args().skip(1);
    let mut isolated = false;
    let mut full = false;
    let mut release = false;
    let mut gradle = false;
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
            "--full" => full = true,
            "--release" => release = true,
            "--gradle-inputs" => gradle = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            _ => return Err(HELP.into()),
        }
    }
    let edition = Edition::select(full, isolated)?;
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
        edition,
        release,
    };
    if gradle {
        if isolated || release || build.abis.len() != ABIS.len() {
            return Err(HELP.into());
        }
        return build.gradle_inputs();
    }
    let out = build.root.join("target/apk");
    let stage = out.join(format!("work-{}", process::id()));
    fs::create_dir_all(&out)?;
    fs::create_dir(&stage)?;
    let result = build.package(&stage, &out);
    fs::remove_dir_all(&stage)?;
    result
}
