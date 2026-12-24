use serialport::{DataBits, FlowControl, Parity, SerialPortType, StopBits};
use std::io::{Read, Write};
use std::sync::mpsc as std_mpsc;
use std::thread;
use std::time::Duration;
use tokio::sync::mpsc;

pub const COMMON_BAUD_RATES: &[u32] = &[
    9600, 19200, 38400, 57600, 115_200, 230_400, 460_800, 921_600,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPortInfo {
    pub port_name: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SerialDataBits {
    Five,
    Six,
    Seven,
    #[default]
    Eight,
}

impl SerialDataBits {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Five => "5",
            Self::Six => "6",
            Self::Seven => "7",
            Self::Eight => "8",
        }
    }

    fn to_serialport(self) -> DataBits {
        match self {
            Self::Five => DataBits::Five,
            Self::Six => DataBits::Six,
            Self::Seven => DataBits::Seven,
            Self::Eight => DataBits::Eight,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SerialParity {
    #[default]
    None,
    Odd,
    Even,
}

impl SerialParity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Odd => "Odd",
            Self::Even => "Even",
        }
    }

    fn to_serialport(self) -> Parity {
        match self {
            Self::None => Parity::None,
            Self::Odd => Parity::Odd,
            Self::Even => Parity::Even,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SerialStopBits {
    #[default]
    One,
    Two,
}

impl SerialStopBits {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Two => "2",
        }
    }

    fn to_serialport(self) -> StopBits {
        match self {
            Self::One => StopBits::One,
            Self::Two => StopBits::Two,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SerialFlowControl {
    #[default]
    None,
    Software,
    Hardware,
}

impl SerialFlowControl {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Software => "XON/XOFF",
            Self::Hardware => "RTS/CTS",
        }
    }

    fn to_serialport(self) -> FlowControl {
        match self {
            Self::None => FlowControl::None,
            Self::Software => FlowControl::Software,
            Self::Hardware => FlowControl::Hardware,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialConfig {
    pub port: String,
    pub baud_rate: u32,
    pub data_bits: SerialDataBits,
    pub parity: SerialParity,
    pub stop_bits: SerialStopBits,
    pub flow_control: SerialFlowControl,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            port: String::new(),
            baud_rate: 115_200,
            data_bits: SerialDataBits::Eight,
            parity: SerialParity::None,
            stop_bits: SerialStopBits::One,
            flow_control: SerialFlowControl::None,
        }
    }
}

impl SerialConfig {
    pub fn short_title(&self) -> String {
        let short = self
            .port
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.port);
        format!("{short} @ {}", self.baud_rate)
    }
}

pub fn list_serial_ports() -> Vec<SerialPortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut out: Vec<SerialPortInfo> = ports
        .into_iter()
        .map(|p| {
            let desc = match p.port_type {
                SerialPortType::UsbPort(info) => {
                    let product = info.product.filter(|s| !s.trim().is_empty());
                    let manufacturer = info.manufacturer.filter(|s| !s.trim().is_empty());
                    match (manufacturer, product) {
                        (Some(m), Some(pr)) => Some(format!("{m} - {pr}")),
                        (None, Some(pr)) => Some(pr),
                        (Some(m), None) => Some(m),
                        (None, None) => Some("USB Serial".to_string()),
                    }
                }
                SerialPortType::BluetoothPort => Some("Bluetooth".to_string()),
                SerialPortType::PciPort => Some("PCI".to_string()),
                SerialPortType::Unknown => None,
            };
            let label = match desc {
                Some(d) => format!("{} ({d})", p.port_name),
                None => p.port_name.clone(),
            };
            SerialPortInfo {
                port_name: p.port_name,
                label,
            }
        })
        .collect();
    out.sort_by(|a, b| a.port_name.cmp(&b.port_name));
    out
}

#[derive(Debug)]
pub enum SerialCommand {
    Data(Vec<u8>),
    Close,
}

#[derive(Debug)]
pub enum SerialEvent {
    Connected,
    Output(Vec<u8>),
    Error(String),
    Closed,
}

pub struct SerialSession {
    pub cmd_tx: std_mpsc::Sender<SerialCommand>,
    pub evt_rx: mpsc::Receiver<SerialEvent>,
}

impl SerialSession {
    pub fn send_bytes(&self, data: Vec<u8>) {
        let _ = self.cmd_tx.send(SerialCommand::Data(data));
    }

    pub fn close(&self) {
        let _ = self.cmd_tx.send(SerialCommand::Close);
    }
}

impl Drop for SerialSession {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(SerialCommand::Close);
    }
}

const SERIAL_REPAINT_COALESCE: Duration = Duration::from_millis(8);

pub fn spawn_serial_session(config: SerialConfig, ctx: egui::Context) -> SerialSession {
    let (cmd_tx, cmd_rx) = std_mpsc::channel::<SerialCommand>();
    let (evt_tx, evt_rx) = mpsc::channel::<SerialEvent>(256);

    thread::Builder::new()
        .name(format!("serial-{}", config.port))
        .spawn(move || {
            let port_result = serialport::new(&config.port, config.baud_rate)
                .data_bits(config.data_bits.to_serialport())
                .parity(config.parity.to_serialport())
                .stop_bits(config.stop_bits.to_serialport())
                .flow_control(config.flow_control.to_serialport())
                .timeout(Duration::from_millis(100))
                .open();

            let mut port = match port_result {
                Ok(p) => p,
                Err(e) => {
                    let _ = evt_tx.blocking_send(SerialEvent::Error(format!(
                        "Failed to open {}: {e}",
                        config.port
                    )));
                    let _ = evt_tx.blocking_send(SerialEvent::Closed);
                    ctx.request_repaint();
                    return;
                }
            };

            let _ = evt_tx.blocking_send(SerialEvent::Connected);
            ctx.request_repaint();

            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let writer_handle = match port.try_clone() {
                Ok(mut write_port) => {
                    let stop_w = std::sync::Arc::clone(&stop);
                    let evt_tx_w = evt_tx.clone();
                    let ctx_w = ctx.clone();
                    Some(
                        thread::Builder::new()
                            .name(format!("serial-wr-{}", config.port))
                            .spawn(move || {
                                while let Ok(cmd) = cmd_rx.recv() {
                                    match cmd {
                                        SerialCommand::Data(bytes) => {
                                            if let Err(e) = write_port.write_all(&bytes) {
                                                let _ = evt_tx_w.blocking_send(SerialEvent::Error(
                                                    format!("Write error: {e}"),
                                                ));
                                                ctx_w.request_repaint();
                                                break;
                                            }
                                            let _ = write_port.flush();
                                        }
                                        SerialCommand::Close => break,
                                    }
                                }
                                stop_w.store(true, std::sync::atomic::Ordering::Release);
                            })
                            .expect("failed to spawn serial writer thread"),
                    )
                }
                Err(_) => {
                    // Fallback to single-thread loop if platform does not support try_clone
                    let mut buf = [0u8; 4096];
                    let mut last_repaint = std::time::Instant::now() - SERIAL_REPAINT_COALESCE;
                    let mut repaint_scheduled = false;
                    loop {
                        let mut should_close = false;
                        loop {
                            match cmd_rx.try_recv() {
                                Ok(SerialCommand::Data(bytes)) => {
                                    if let Err(e) = port.write_all(&bytes) {
                                        let _ = evt_tx.blocking_send(SerialEvent::Error(format!(
                                            "Write error: {e}"
                                        )));
                                        should_close = true;
                                        break;
                                    }
                                    let _ = port.flush();
                                }
                                Ok(SerialCommand::Close)
                                | Err(std_mpsc::TryRecvError::Disconnected) => {
                                    should_close = true;
                                    break;
                                }
                                Err(std_mpsc::TryRecvError::Empty) => break,
                            }
                        }
                        if should_close {
                            break;
                        }
                        match port.read(&mut buf) {
                            Ok(n) if n > 0 => {
                                if evt_tx
                                    .blocking_send(SerialEvent::Output(buf[..n].to_vec()))
                                    .is_err()
                                {
                                    break;
                                }
                                let elapsed = last_repaint.elapsed();
                                if elapsed >= SERIAL_REPAINT_COALESCE {
                                    ctx.request_repaint();
                                    last_repaint = std::time::Instant::now();
                                    repaint_scheduled = false;
                                } else if !repaint_scheduled {
                                    ctx.request_repaint_after(SERIAL_REPAINT_COALESCE - elapsed);
                                    repaint_scheduled = true;
                                }
                            }
                            Ok(_) => {}
                            Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                            Err(e) => {
                                let _ = evt_tx.blocking_send(SerialEvent::Error(format!(
                                    "Read error: {e}"
                                )));
                                break;
                            }
                        }
                    }
                    let _ = evt_tx.blocking_send(SerialEvent::Closed);
                    ctx.request_repaint();
                    return;
                }
            };

            let mut buf = [0u8; 4096];
            let mut last_repaint = std::time::Instant::now() - SERIAL_REPAINT_COALESCE;
            let mut repaint_scheduled = false;
            while !stop.load(std::sync::atomic::Ordering::Acquire) {
                match port.read(&mut buf) {
                    Ok(n) if n > 0 => {
                        if evt_tx
                            .blocking_send(SerialEvent::Output(buf[..n].to_vec()))
                            .is_err()
                        {
                            break;
                        }
                        let elapsed = last_repaint.elapsed();
                        if elapsed >= SERIAL_REPAINT_COALESCE {
                            ctx.request_repaint();
                            last_repaint = std::time::Instant::now();
                            repaint_scheduled = false;
                        } else if !repaint_scheduled {
                            ctx.request_repaint_after(SERIAL_REPAINT_COALESCE - elapsed);
                            repaint_scheduled = true;
                        }
                    }
                    Ok(_) => {}
                    Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(e) => {
                        let _ =
                            evt_tx.blocking_send(SerialEvent::Error(format!("Read error: {e}")));
                        break;
                    }
                }
            }

            if let Some(h) = writer_handle {
                let _ = h.join();
            }
            let _ = evt_tx.blocking_send(SerialEvent::Closed);
            ctx.request_repaint();
        })
        .expect("failed to spawn serial thread");

    SerialSession { cmd_tx, evt_rx }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_115200_8n1() {
        let cfg = SerialConfig::default();
        assert_eq!(cfg.baud_rate, 115_200);
        assert_eq!(cfg.data_bits, SerialDataBits::Eight);
        assert_eq!(cfg.parity, SerialParity::None);
        assert_eq!(cfg.stop_bits, SerialStopBits::One);
        assert_eq!(cfg.flow_control, SerialFlowControl::None);
    }

    #[test]
    fn short_title_strips_device_path() {
        let cfg = SerialConfig {
            port: "/dev/ttyUSB0".to_string(),
            baud_rate: 9600,
            ..Default::default()
        };
        assert_eq!(cfg.short_title(), "ttyUSB0 @ 9600");
    }
}
