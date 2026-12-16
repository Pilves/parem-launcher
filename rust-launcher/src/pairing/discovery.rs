//! Use Android's DNS-SD callbacks only while a pairing reply is active.
//! Resolve one announcement at a time for Android 11 compatibility. Only an
//! announcement naming one of this device's addresses is used, and only its
//! port: the connection itself always goes to loopback. The port is not
//! authenticated, so a spoofed record can make setup fail, but SPAKE2 limits
//! it to one guess at the code.
use jni::{
    JNIEnv,
    errors::Result,
    objects::{JClass, JObject},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Service {
    Pair,
    Connect,
}

struct Listener<'j> {
    object: JObject<'j>,
    queue: JObject<'j>,
}
impl<'j> Listener<'j> {
    fn new(env: &mut JNIEnv<'j>, class: &JClass) -> Result<Self> {
        let queue = env.new_object(
            "java/util/concurrent/LinkedBlockingQueue",
            "(I)V",
            &[32.into()],
        )?;
        let object = env.new_object(
            class,
            "(Ljava/util/concurrent/LinkedBlockingQueue;)V",
            &[(&queue).into()],
        )?;
        Ok(Self { object, queue })
    }

    fn poll<'a>(&self, env: &mut JNIEnv<'a>, until: Instant) -> Result<Option<JObject<'a>>> {
        let millis = until.saturating_duration_since(Instant::now()).as_millis() as i64;
        if millis == 0 {
            return Ok(None);
        }
        let unit = env
            .get_static_field(
                "java/util/concurrent/TimeUnit",
                "MILLISECONDS",
                "Ljava/util/concurrent/TimeUnit;",
            )?
            .l()?;
        let found = env
            .call_method(
                &self.queue,
                "poll",
                "(JLjava/util/concurrent/TimeUnit;)Ljava/lang/Object;",
                &[millis.into(), (&unit).into()],
            )?
            .l()?;
        if found.is_null() || env.is_same_object(&found, &self.object)? {
            return Ok(None);
        }
        Ok(Some(found))
    }
}

fn local_port(env: &mut JNIEnv, info: &JObject) -> Result<Option<u16>> {
    let host = env
        .call_method(info, "getHost", "()Ljava/net/InetAddress;", &[])?
        .l()?;
    if host.is_null() {
        return Ok(None);
    }
    let interface = env
        .call_static_method(
            "java/net/NetworkInterface",
            "getByInetAddress",
            "(Ljava/net/InetAddress;)Ljava/net/NetworkInterface;",
            &[(&host).into()],
        )?
        .l()?;
    if interface.is_null() {
        return Ok(None);
    }
    let port = env.call_method(info, "getPort", "()I", &[])?.i()?;
    Ok(u16::try_from(port).ok().filter(|&p| p != 0))
}

fn read(
    env: &mut JNIEnv,
    manager: &JObject,
    class: &JClass,
    listener: &Listener,
    kind: Service,
    mut until: Instant,
) -> Result<Vec<u16>> {
    let mut ports = vec![];
    for _ in 0..32 {
        let found =
            env.with_local_frame::<_, Option<Option<u16>>, jni::errors::Error>(24, |env| {
                let Some(service) = listener.poll(env, until)? else {
                    return Ok(None);
                };
                let resolver = Listener::new(env, class)?;
                env.call_method(manager,"resolveService",
                "(Landroid/net/nsd/NsdServiceInfo;Landroid/net/nsd/NsdManager$ResolveListener;)V",
                &[(&service).into(),(&resolver.object).into()])?;
                let Some(info) = resolver.poll(env, until)? else {
                    return Ok(Some(None));
                };
                Ok(Some(local_port(env, &info)?))
            })?;
        let Some(port) = found else {
            break;
        };
        let Some(port) = port else {
            continue;
        };
        if !ports.contains(&port) {
            ports.push(port);
        }
        if kind == Service::Pair || ports.len() >= 4 {
            break;
        }
        // Collect any coexisting stale entry without keeping the broadcast
        // open for the entire discovery timeout in the usual one-port case.
        until = until.min(Instant::now() + Duration::from_millis(300));
    }
    Ok(ports)
}

pub(super) fn ports(
    env: &mut JNIEnv,
    context: &JObject,
    class: &JClass,
    kind: Service,
    deadline: Instant,
) -> Result<Vec<u16>> {
    let until = deadline.min(Instant::now() + Duration::from_secs(4));
    if until <= Instant::now() {
        return Ok(Vec::new());
    }
    let service = env.new_string("servicediscovery")?;
    let manager = env
        .call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[(&service).into()],
        )?
        .l()?;
    if manager.is_null() {
        return Ok(Vec::new());
    }
    let name = env.new_string(match kind {
        Service::Pair => "_adb-tls-pairing._tcp",
        Service::Connect => "_adb-tls-connect._tcp",
    })?;
    let listener = Listener::new(env, class)?;
    env.call_method(
        &manager,
        "discoverServices",
        "(Ljava/lang/String;ILandroid/net/nsd/NsdManager$DiscoveryListener;)V",
        &[(&name).into(), 1.into(), (&listener.object).into()],
    )?;
    let result = read(env, &manager, class, &listener, kind, until);
    if env.exception_check()? {
        env.exception_clear()?;
    }
    let stopped = env.call_method(
        &manager,
        "stopServiceDiscovery",
        "(Landroid/net/nsd/NsdManager$DiscoveryListener;)V",
        &[(&listener.object).into()],
    );
    if stopped.is_err() {
        env.exception_clear()?;
    }
    result
}
