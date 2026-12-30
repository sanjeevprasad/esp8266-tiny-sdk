//! WiFi station mode.

use core::fmt;

use esp8266_sys as sys;

pub enum Error {
    SsidLength,
    PasswordLength,
    Sdk,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::SsidLength => "SSID must be 1 to 32 bytes",
            Error::PasswordLength => "password is longer than 64 bytes",
            Error::Sdk => "the SDK rejected the configuration",
        })
    }
}

/// Sets the credentials without writing them to flash. Call from `user_init`.
pub fn configure(ssid: &str, password: &str) -> Result<(), Error> {
    // SAFETY: all-zero bytes are a valid StationConfig.
    let mut config: sys::StationConfig = unsafe { core::mem::zeroed() };

    if ssid.is_empty() {
        return Err(Error::SsidLength);
    }
    let Some(destination) = config.ssid.get_mut(..ssid.len()) else {
        return Err(Error::SsidLength);
    };
    destination.copy_from_slice(ssid.as_bytes());

    let Some(destination) = config.password.get_mut(..password.len()) else {
        return Err(Error::PasswordLength);
    };
    destination.copy_from_slice(password.as_bytes());

    if !sys::wifi_set_opmode_current(sys::STATION_MODE) {
        return Err(Error::Sdk);
    }
    // SAFETY: `config` is valid for the call; the SDK copies it.
    if !unsafe { sys::wifi_station_set_config_current(&mut config) } {
        return Err(Error::Sdk);
    }
    Ok(())
}

/// Starts connecting. Call after the SDK has finished initialising.
pub fn connect() -> Result<(), Error> {
    if !sys::wifi_station_connect() {
        return Err(Error::Sdk);
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub enum Status {
    Idle,
    Connecting,
    WrongPassword,
    NoAccessPoint,
    Failed,
    Connected,
    Unknown,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Idle => "idle",
            Status::Connecting => "connecting",
            Status::WrongPassword => "wrong password",
            Status::NoAccessPoint => "network not found",
            Status::Failed => "connection failed",
            Status::Connected => "connected",
            Status::Unknown => "unknown",
        })
    }
}

pub fn status() -> Status {
    match sys::wifi_station_get_connect_status() {
        sys::STATION_IDLE => Status::Idle,
        sys::STATION_CONNECTING => Status::Connecting,
        sys::STATION_WRONG_PASSWORD => Status::WrongPassword,
        sys::STATION_NO_AP_FOUND => Status::NoAccessPoint,
        sys::STATION_CONNECT_FAIL => Status::Failed,
        sys::STATION_GOT_IP => Status::Connected,
        _ => Status::Unknown,
    }
}
