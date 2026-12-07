// Grants Parem WRITE_SECURE_SETTINGS over WebUSB. Fixed package allowlist:
// nothing from the URL ever reaches the shell command, so this page cannot
// be pointed at any other app.
import { Adb, AdbDaemonTransport, AdbDaemonWebUsbDeviceManager } from "./vendor/tango.bundle.js";

const ALLOWED = ["com.parem.launcher", "com.parem.launcher.debug"];
const PERMISSION = "android.permission.WRITE_SECURE_SETTINGS";

// pilves.github.io is shared by every Pages site on the account, so anything
// stored here is readable by them. The adb key therefore lives only in memory
// and dies with the tab. It stays extractable because Tango signs the AUTH
// token in JS from the PKCS#8 bytes.
const credentialStore = {
  key: undefined,
  async generateKey() {
    const { privateKey } = await crypto.subtle.generateKey(
      { name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-1" },
      true,
      ["sign", "verify"],
    );
    this.key = { buffer: new Uint8Array(await crypto.subtle.exportKey("pkcs8", privateKey)), name: `Parem grant page@${location.hostname}` };
    return this.key;
  },
  async *iterateKeys() {
    if (this.key) yield this.key;
  },
};

// Earlier versions of this page kept the key in IndexedDB "Tango"; remove it.
try {
  indexedDB.deleteDatabase("Tango");
} catch {
  // IndexedDB unavailable or blocked: nothing stored here to remove.
}

const button = document.getElementById("grant");
const status = document.getElementById("status");
const say = (text) => { status.textContent = text; };

const requested = new URLSearchParams(location.search).get("pkg");
const pkg = requested === null ? ALLOWED[0] : ALLOWED.find((p) => p === requested);
if (pkg) {
  document.getElementById("command").textContent = `adb shell pm grant ${pkg} ${PERMISSION}`;
}

const manager = AdbDaemonWebUsbDeviceManager.BROWSER;
if (!pkg) {
  button.disabled = true;
  say("This link is not a Parem link. Nothing will be granted.");
} else if (!manager) {
  button.disabled = true;
  say("This browser cannot talk to USB devices. Open this page in Chrome or Edge on a computer, or use the command below.");
}

button.addEventListener("click", async () => {
  button.disabled = true;
  let adb;
  let device;
  try {
    say("Pick your phone in the browser's list…");
    device = await manager.requestDevice();
    if (!device) {
      say("No phone picked.");
      return;
    }
    let connection;
    try {
      connection = await device.connect();
    } catch (e) {
      // A native adb server on this computer holds the USB interface
      say("The phone is busy with another adb program. Run \"adb kill-server\" in a terminal (or close Android Studio), then try again.");
      console.error(e);
      return;
    }
    say("Tap Allow on the phone if it asks about USB debugging…");
    const transport = await AdbDaemonTransport.authenticate({
      serial: device.serial,
      connection,
      credentialStore,
    });
    adb = new Adb(transport);
    const shell = adb.subprocess.noneProtocol;

    const path = await shell.spawnWaitText(["pm", "path", pkg]);
    if (!path.includes("package:")) {
      say("Parem is not installed on this phone.");
      return;
    }
    const out = (await shell.spawnWaitText(["pm", "grant", pkg, PERMISSION])).trim();
    const dump = await shell.spawnWaitText(["dumpsys", "package", pkg]);
    if (dump.includes(`${PERMISSION}: granted=true`)) {
      say("Done. Parem can now switch grayscale. You can unplug the phone.");
    } else {
      say(`The phone refused: ${out || "unknown error"}. Some phones need an extra switch in Developer options, such as "USB debugging (Security settings)".`);
    }
  } catch (e) {
    console.error(e);
    say(`Something went wrong: ${e && e.message ? e.message : e}. Unplug the phone, plug it back in, and try again.`);
  } finally {
    if (adb) await adb.close().catch(() => {});
    // USB permission is per origin too; don't leave the phone reachable by
    // other sites on pilves.github.io.
    if (device && typeof device.raw.forget === "function") await device.raw.forget().catch(() => {});
    button.disabled = !pkg || !manager;
  }
});
