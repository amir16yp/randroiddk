//! HTTP, network state, Bluetooth and handing things to other apps, all through
//! the system's Java classes.

use crate::device::service;
use crate::{Access, App, BluetoothDevice, Network, NetworkKind, Pending, PermissionState, Request, Response};
use jni::{
    errors::Result,
    objects::{GlobalRef, JByteArray, JObject, JString, JValue},
    JNIEnv,
};
use std::sync::Arc;

const CHUNK: usize = 64 * 1024;

fn string<'a>(env: &mut JNIEnv<'a>, value: &JObject) -> Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    Ok(env.get_string(<&JString>::from(value))?.into())
}

/// Calls `write` on a Java `OutputStream`.
fn write_all(env: &mut JNIEnv, stream: &JObject, data: &[u8]) -> Result<()> {
    let array = env.byte_array_from_slice(data)?;
    env.call_method(stream, "write", "([B)V", &[JValue::Object(&array)])?;
    env.call_method(stream, "flush", "()V", &[])?;
    Ok(())
}

/// One `read` from a Java `InputStream`; `None` at its end.
fn read_some(env: &mut JNIEnv, stream: &JObject, array: &JByteArray) -> Result<Option<Vec<u8>>> {
    let n = env.call_method(stream, "read", "([B)I", &[JValue::Object(array)])?.i()?;
    if n < 0 {
        return Ok(None);
    }
    let mut data = vec![0i8; n as usize];
    env.get_byte_array_region(array, 0, &mut data)?;
    Ok(Some(data.into_iter().map(|b| b as u8).collect()))
}

/// `Ok(None)` if the body is over the limit.
fn exchange(env: &mut JNIEnv, request: &Request) -> Result<Option<Response>> {
    let url = env.new_string(&request.url)?;
    let url = env.new_object("java/net/URL", "(Ljava/lang/String;)V", &[JValue::Object(&url)])?;
    let http = env.call_method(&url, "openConnection", "()Ljava/net/URLConnection;", &[])?.l()?;
    let timeout = request.timeout.as_millis().min(i32::MAX as u128) as i32;
    env.call_method(&http, "setConnectTimeout", "(I)V", &[JValue::Int(timeout)])?;
    env.call_method(&http, "setReadTimeout", "(I)V", &[JValue::Int(timeout)])?;
    let method = env.new_string(&request.method)?;
    env.call_method(&http, "setRequestMethod", "(Ljava/lang/String;)V", &[JValue::Object(&method)])?;
    for (name, value) in &request.headers {
        env.with_local_frame(4, |env| {
            let (name, value) = (env.new_string(name)?, env.new_string(value)?);
            env.call_method(
                &http,
                "addRequestProperty",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&name), JValue::Object(&value)],
            )?;
            Ok::<_, jni::errors::Error>(())
        })?;
    }
    if !request.body.is_empty() {
        env.call_method(&http, "setDoOutput", "(Z)V", &[JValue::Bool(1)])?;
        let out = env.call_method(&http, "getOutputStream", "()Ljava/io/OutputStream;", &[])?.l()?;
        write_all(env, &out, &request.body)?;
        env.call_method(&out, "close", "()V", &[])?;
    }
    let status = env.call_method(&http, "getResponseCode", "()I", &[])?.i()?;

    let mut headers = Vec::new();
    for i in 0.. {
        let header = env.with_local_frame(4, |env| {
            let value = env.call_method(&http, "getHeaderField", "(I)Ljava/lang/String;", &[JValue::Int(i)])?.l()?;
            if value.is_null() {
                return Ok(None);
            }
            let name = env.call_method(&http, "getHeaderFieldKey", "(I)Ljava/lang/String;", &[JValue::Int(i)])?.l()?;
            Ok::<_, jni::errors::Error>(Some((string(env, &name)?, string(env, &value)?)))
        })?;
        match header {
            // The status line comes back as a header without a name.
            Some((name, value)) if !name.is_empty() => headers.push((name, value)),
            Some(_) => {}
            None => break,
        }
    }

    // Error statuses keep their body on a different stream, if they have one.
    let source = if status >= 400 { "getErrorStream" } else { "getInputStream" };
    let stream = env.call_method(&http, source, "()Ljava/io/InputStream;", &[])?.l()?;
    let mut body = Vec::new();
    if !stream.is_null() {
        let array = env.new_byte_array(CHUNK as i32)?;
        while let Some(data) = read_some(env, &stream, &array)? {
            body.extend(data);
            if body.len() > request.max_bytes {
                env.call_method(&http, "disconnect", "()V", &[])?;
                return Ok(None);
            }
        }
        env.call_method(&stream, "close", "()V", &[])?;
    }
    Ok(Some(Response { status: status as u16, headers, body }))
}

/// An open serial (RFCOMM) link to a paired device. Clones share it, and it
/// closes when the last one goes.
#[derive(Clone)]
pub struct BluetoothSocket(Arc<Link>);

struct Link {
    app: App,
    socket: GlobalRef,
    input: GlobalRef,
    output: GlobalRef,
}

impl Link {
    fn close(&self) {
        self.app.java().with(|env, _| {
            env.call_method(&self.socket, "close", "()V", &[])?;
            Ok(())
        });
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.close();
    }
}

impl BluetoothSocket {
    pub fn write(&self, data: &[u8]) -> std::result::Result<(), String> {
        self.0.app.java().try_with(|env, _| write_all(env, &self.0.output, data))
    }

    /// Waits for data, so call it from [`App::spawn`]. An error means the link
    /// is gone.
    pub fn read(&self) -> std::result::Result<Vec<u8>, String> {
        let data = self.0.app.java().try_with(|env, _| {
            let array = env.new_byte_array(4096)?;
            read_some(env, &self.0.input, &array)
        })?;
        data.ok_or_else(|| "connection closed".into())
    }

    /// Ends the link, which also wakes a waiting [`BluetoothSocket::read`].
    pub fn close(&self) {
        self.0.close();
    }
}

fn adapter<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> Result<JObject<'a>> {
    let manager = service(env, activity, "bluetooth")?;
    env.call_method(&manager, "getAdapter", "()Landroid/bluetooth/BluetoothAdapter;", &[])?.l()
}

impl App {
    /// Runs `work` on its own thread.
    pub fn spawn<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Pending<T> {
        Pending::spawn(work)
    }

    /// Sends a request without blocking. HTTPS uses the system's certificates.
    /// List `"internet"` under `permissions`; plain `http://` also needs
    /// `cleartext = true`.
    pub fn http(&self, request: Request) -> Pending<std::result::Result<Response, String>> {
        let app = self.clone();
        Pending::spawn(move || {
            if app.permission("internet") != PermissionState::Granted {
                return Err("add \"internet\" to permissions in Cargo.toml".into());
            }
            app.java()
                .try_with(|env, _| exchange(env, &request))?
                .ok_or_else(|| "response too large".into())
        })
    }

    /// `http(Request::get(url))`.
    pub fn get(&self, url: &str) -> Pending<std::result::Result<Response, String>> {
        self.http(Request::get(url))
    }

    /// What the device is connected through. List `"network"` under
    /// `permissions`.
    pub fn network(&self) -> Access<Network> {
        self.with_permission("network", || {
            self.java().with(|env, activity| {
                let mut network = Network { kind: NetworkKind::Offline, internet: false, metered: false, vpn: false };
                let manager = service(env, activity, "connectivity")?;
                let active = env.call_method(&manager, "getActiveNetwork", "()Landroid/net/Network;", &[])?.l()?;
                if active.is_null() {
                    return Ok(network);
                }
                let can = env
                    .call_method(
                        &manager,
                        "getNetworkCapabilities",
                        "(Landroid/net/Network;)Landroid/net/NetworkCapabilities;",
                        &[JValue::Object(&active)],
                    )?
                    .l()?;
                if can.is_null() {
                    return Ok(network);
                }
                let mut ask = |method: &str, n: i32| env.call_method(&can, method, "(I)Z", &[JValue::Int(n)])?.z();
                network.kind = if ask("hasTransport", 1)? {
                    NetworkKind::Wifi
                } else if ask("hasTransport", 0)? {
                    NetworkKind::Cellular
                } else if ask("hasTransport", 3)? {
                    NetworkKind::Ethernet
                } else {
                    NetworkKind::Other
                };
                network.vpn = ask("hasTransport", 4)?;
                // NET_CAPABILITY_VALIDATED and NET_CAPABILITY_NOT_METERED
                network.internet = ask("hasCapability", 16)?;
                network.metered = !ask("hasCapability", 11)?;
                Ok(network)
            })
        })
    }

    /// Paired devices. `Unavailable` if Bluetooth is off or missing. List
    /// `"bluetooth"` under `permissions`.
    pub fn bluetooth_devices(&self) -> Access<Vec<BluetoothDevice>> {
        self.with_permission("bluetooth", || {
            self.java()
                .with(|env, activity| {
                    let adapter = adapter(env, activity)?;
                    if adapter.is_null() || !env.call_method(&adapter, "isEnabled", "()Z", &[])?.z()? {
                        return Ok(None);
                    }
                    let set = env.call_method(&adapter, "getBondedDevices", "()Ljava/util/Set;", &[])?.l()?;
                    let all = env.call_method(&set, "toArray", "()[Ljava/lang/Object;", &[])?.l()?;
                    let all = jni::objects::JObjectArray::from(all);
                    let mut devices = Vec::new();
                    for i in 0..env.get_array_length(&all)? {
                        devices.push(env.with_local_frame(4, |env| {
                            let device = env.get_object_array_element(&all, i)?;
                            let name = env.call_method(&device, "getName", "()Ljava/lang/String;", &[])?.l()?;
                            let address = env.call_method(&device, "getAddress", "()Ljava/lang/String;", &[])?.l()?;
                            Ok::<_, jni::errors::Error>(BluetoothDevice {
                                name: string(env, &name)?,
                                address: string(env, &address)?,
                            })
                        })?);
                    }
                    Ok(Some(devices))
                })
                .flatten()
        })
    }

    /// Opens a serial link (the Serial Port Profile) to a paired device.
    pub fn bluetooth_connect(&self, address: &str) -> Pending<std::result::Result<BluetoothSocket, String>> {
        let (app, address) = (self.clone(), address.to_owned());
        Pending::spawn(move || {
            if app.permission("bluetooth") != PermissionState::Granted {
                return Err("Bluetooth permission not granted".into());
            }
            let (socket, input, output) = app.java().try_with(|env, activity| {
                let adapter = adapter(env, activity)?;
                let address = env.new_string(&address)?;
                let device = env
                    .call_method(
                        &adapter,
                        "getRemoteDevice",
                        "(Ljava/lang/String;)Landroid/bluetooth/BluetoothDevice;",
                        &[JValue::Object(&address)],
                    )?
                    .l()?;
                let id = env.new_string("00001101-0000-1000-8000-00805F9B34FB")?;
                let id = env
                    .call_static_method("java/util/UUID", "fromString", "(Ljava/lang/String;)Ljava/util/UUID;", &[JValue::Object(&id)])?
                    .l()?;
                let socket = env
                    .call_method(
                        &device,
                        "createRfcommSocketToServiceRecord",
                        "(Ljava/util/UUID;)Landroid/bluetooth/BluetoothSocket;",
                        &[JValue::Object(&id)],
                    )?
                    .l()?;
                env.call_method(&socket, "connect", "()V", &[])?;
                let input = env.call_method(&socket, "getInputStream", "()Ljava/io/InputStream;", &[])?.l()?;
                let output = env.call_method(&socket, "getOutputStream", "()Ljava/io/OutputStream;", &[])?.l()?;
                Ok((env.new_global_ref(socket)?, env.new_global_ref(input)?, env.new_global_ref(output)?))
            })?;
            Ok(BluetoothSocket(Arc::new(Link { app: app.clone(), socket, input, output })))
        })
    }

    /// Opens a web page, map, mail or phone link in whichever app handles it.
    pub fn open_url(&self, url: &str) -> bool {
        self.java()
            .with(|env, activity| {
                let url = env.new_string(url)?;
                let uri = env
                    .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&url)])?
                    .l()?;
                let action = env.new_string("android.intent.action.VIEW")?;
                let intent = env.new_object(
                    "android/content/Intent",
                    "(Ljava/lang/String;Landroid/net/Uri;)V",
                    &[JValue::Object(&action), JValue::Object(&uri)],
                )?;
                env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
                Ok(())
            })
            .is_some()
    }

    /// Offers `text` to other apps through the system's share sheet.
    pub fn share(&self, text: &str) {
        self.java().with(|env, activity| {
            let action = env.new_string("android.intent.action.SEND")?;
            let intent =
                env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
            let kind = env.new_string("text/plain")?;
            env.call_method(&intent, "setType", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&kind)])?;
            let (key, value) = (env.new_string("android.intent.extra.TEXT")?, env.new_string(text)?);
            env.call_method(
                &intent,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&key), JValue::Object(&value)],
            )?;
            let chooser = env
                .call_static_method(
                    "android/content/Intent",
                    "createChooser",
                    "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                    &[JValue::Object(&intent), JValue::Object(&JObject::null())],
                )?
                .l()?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&chooser)])?;
            Ok(())
        });
    }
}
