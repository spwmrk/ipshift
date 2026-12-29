//! UPnP-IGD discovery and WAN reconnect (SSDP + SOAP).

use std::net::UdpSocket;
use std::thread;
use std::time::{Duration, Instant};

use roxmltree::{Document, Node};
use serde_json::{Value, json};

pub use super::fallback::{custom_http, dhcp_renew};
use crate::http::{self, Request, Url};
use crate::win;

const SSDP: &str = "239.255.255.250:1900";
const DEVICES: [&str; 2] =
    ["urn:schemas-upnp-org:device:InternetGatewayDevice:1", "urn:schemas-upnp-org:device:InternetGatewayDevice:2"];
/// In order of preference: home fibre uses PPPoE.
const SERVICES: [&str; 3] = [
    "urn:schemas-upnp-org:service:WANPPPConnection:1",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
    "urn:schemas-upnp-org:service:WANIPConnection:2",
];
const AGENT: (&str, &str) = ("User-Agent", "IPShift/2.0");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub location: String,
    pub friendly_name: String,
    pub manufacturer: String,
    pub model_name: String,
    pub service_type: String,
    pub control_url: String,
}

impl Service {
    pub fn to_json(&self) -> Value {
        json!({
            "location": self.location, "friendly_name": self.friendly_name, "manufacturer": self.manufacturer,
            "model_name": self.model_name, "service_type": self.service_type, "control_url": self.control_url,
        })
    }

    fn parse(location: &str, xml: &str) -> Option<Self> {
        let doc = Document::parse(xml).ok()?;
        let text = |node: Node, name: &str| {
            let found = node.descendants().find(|n| n.tag_name().name() == name)?.text()?.trim();
            (!found.is_empty()).then(|| found.to_owned())
        };
        let root = doc.root();
        let base = Url::parse(&text(root, "URLBase").unwrap_or_else(|| location.to_owned()))?;
        let (service_type, control) = root
            .descendants()
            .filter(|n| n.tag_name().name() == "service")
            .filter_map(|n| Some((text(n, "serviceType")?, text(n, "controlURL")?)))
            .filter_map(|(kind, url)| Some((SERVICES.iter().position(|s| *s == kind)?, url)))
            .min_by_key(|(rank, _)| *rank)?;
        Some(Self {
            location: location.to_owned(),
            friendly_name: text(root, "friendlyName").unwrap_or_else(|| "UPnP Router".into()),
            manufacturer: text(root, "manufacturer").unwrap_or_default(),
            model_name: text(root, "modelName").unwrap_or_default(),
            service_type: SERVICES[service_type].to_owned(),
            control_url: base.join(&control),
        })
    }

    fn call(&self, action: &str) -> Result<(), String> {
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
             <u:{action} xmlns:u=\"{}\"/></s:Body></s:Envelope>",
            self.service_type
        );
        let soap_action = format!("\"{}#{action}\"", self.service_type);
        let headers = [AGENT, ("Content-Type", "text/xml; charset=\"utf-8\""), ("SOAPACTION", soap_action.as_str())];
        let timeout = Duration::from_secs(5);
        http::fetch(&Request {
            method: "POST",
            url: &self.control_url,
            headers: &headers,
            body: body.as_bytes(),
            timeout,
        })
        .map(drop)
        .map_err(|e| e.to_string())
    }
}

/// Find WAN connection services on the local network.
pub fn discover(wait: Duration) -> Vec<Service> {
    search(wait)
        .unwrap_or_default()
        .iter()
        .filter_map(|location| {
            let timeout = Duration::from_millis(2500);
            let resp =
                http::fetch(&Request { method: "GET", url: location, headers: &[AGENT], body: b"", timeout }).ok()?;
            Service::parse(location, &resp.text())
        })
        .collect()
}

fn search(wait: Duration) -> std::io::Result<Vec<String>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_multicast_ttl_v4(2)?;
    socket.set_read_timeout(Some(Duration::from_millis(400)))?;
    for target in DEVICES.iter().chain(&SERVICES) {
        let msg =
            format!("M-SEARCH * HTTP/1.1\r\nHOST: {SSDP}\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n");
        let _ = socket.send_to(msg.as_bytes(), SSDP);
    }
    let mut found: Vec<String> = Vec::new();
    let deadline = Instant::now() + wait;
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        let Ok((n, _)) = socket.recv_from(&mut buf) else { continue };
        for line in String::from_utf8_lossy(&buf[..n]).lines() {
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("location")
                && !found.iter().any(|f| f == value.trim())
                && found.len() < 16
            {
                found.push(value.trim().to_owned());
            }
        }
    }
    Ok(found)
}

pub enum Failure {
    NoRouter(String),
    Refused(String),
}

/// ForceTermination and RequestConnection. (The HG8045X6-12 answers HTTP 200 to this but ignores it.)
pub fn reconnect(on_status: &dyn Fn(&str, &str)) -> Result<Service, Failure> {
    on_status("discovering", "กำลังค้นหาเราเตอร์ผ่าน UPnP-IGD...");
    let Some(service) = discover(Duration::from_millis(2500)).into_iter().next() else {
        return Err(Failure::NoRouter(format!(
            "ไม่พบเราเตอร์ที่เปิด UPnP-IGD ในเครือข่าย (Gateway: {}) — กรุณาเปิด UPnP ในหน้าตั้งค่าเราเตอร์ หรือเลือกโหมดอื่น",
            win::default_gateway()
        )));
    };
    on_status("terminating", &format!("พบ {} — กำลังตัดการเชื่อมต่อ WAN...", service.friendly_name));
    service.call("ForceTermination").map_err(|e| {
        Failure::Refused(format!("ส่งคำสั่ง ForceTermination ไปยัง {} ไม่สำเร็จ ({e})", service.friendly_name))
    })?;
    thread::sleep(Duration::from_millis(800));
    on_status("requesting", "กำลังสั่งเราเตอร์เชื่อมต่อ WAN ใหม่ (RequestConnection)...");
    // Some routers dial again on their own and refuse this one.
    if let Err(e) = service.call("RequestConnection") {
        crate::log!("upnp: RequestConnection refused: {e}");
    }
    Ok(service)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_pppoe_and_resolves_the_control_url() {
        let service = |kind: &str, url: &str| {
            format!("<service><serviceType>{kind}</serviceType><controlURL>{url}</controlURL></service>")
        };
        let xml = format!(
            "<root xmlns=\"urn:schemas-upnp-org:device-1-0\"><device><friendlyName>HG</friendlyName>{}{}</device></root>",
            service(SERVICES[1], "/ip"),
            service(SERVICES[0], "ppp")
        );
        let found = Service::parse("http://192.168.1.1:49652/x/desc.xml", &xml).unwrap();
        assert_eq!(
            (found.control_url.as_str(), found.service_type.as_str()),
            ("http://192.168.1.1:49652/x/ppp", SERVICES[0])
        );
        assert_eq!(found.friendly_name, "HG");
        assert!(Service::parse("http://h/", "<root/>").is_none() && Service::parse("http://h/", "not xml").is_none());
    }
}
