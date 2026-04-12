use core::{
    fmt::{Display, Formatter, Result as FmtResult},
    mem::size_of,
};

pub const REQUEST_LEN: usize = 64;
pub const RESPONSE_LEN: usize = 16;
pub const FANS: usize = 6;
pub const LEDS: usize = 2;
pub const THERMISTORS: usize = 4;
pub const SETPOINTS: usize = 6;

/// Request type marker
pub trait IsRequest {
    /// Request data
    type RequestData;

    /// Response data
    type ResponseData;

    /// Request type
    const REQUEST_TYPE: RequestType;
}

/// Protocol result
pub type Result<T, E = Error> = core::result::Result<T, E>;

macro_rules! subject_types {
    ($($(#[$($type_meta:meta)*])* $type_id:ident { $($(#[$($var_meta:meta)*])* $var_id:ident => $var_name:literal,)* })*) => {
        $(
            $(#[$($type_meta)*])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub enum $type_id {
                $($(#[$($var_meta)*])* $var_id,)*
            }

            impl AsRef<str> for $type_id {
                fn as_ref(&self) -> &'static str {
                    match self {
                        $(Self::$var_id => $var_name,)*
                    }
                }
            }

            impl Display for $type_id {
                fn fmt(&self, f: &mut Formatter) -> FmtResult {
                    self.as_ref().fmt(f)
                }
            }
        )*
    };
}

subject_types! {
    EnumType {
        RequestType => "request type",
        FanMode => "fan mode",
        VoltageRail => "voltage rail",
        LedEffectMode => "LED effect",
        LedSpeed => "LED speed",
        LedDirection => "LED direction",
    }
    DataType {
        Response => "response",
        Bootloader => "bootloader",
        Firmware => "firmware",
        ThermistorsPresence => "thermistors presence",
        ThermistorTemperature => "thermistor temperature",
        RailVoltage => "rail voltage",
        FanMode => "fan mode",
        FanRpm => "fan RPM",
        FanDuty => "fan duty",
        FanProfile => "fan profile",
        Percents => "percents",
        Rpm => "RPM",
        CentiCelsius => "centi celsius",
        CentiVolts => "centi volts",
        LedChannelState => "LED channel state",
        LedEffect => "LED effect",
        Color => "color",
    }
    ChannelType {
        Thermistor => "thermistor",
        Fan => "fan",
        Led => "led",
    }
    ValueType {
        CentiCelsius => "centi celsius",
        CentiVolts => "centi volts",
        Percents => "percents",
        Rpm => "rpm",
    }
}

/// Protocol error
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// Bad status
    #[error("Bad status ({0})")]
    BadStatus(u8),
    /// Bad channel
    #[error("Bad channel {0} ({1})")]
    BadChannel(ChannelType, u8),
    /// Bad value
    #[error("Bad value {0} ({1})")]
    BadValue(ValueType, u16),
    /// Unknown enum value
    #[error("Unknown enum value {0} ({1})")]
    UnknownEnumValue(EnumType, u8),
    /// Insufficient data for response
    #[error("Insufficient data for {0} ({1} < {2})")]
    InsufficientData(DataType, usize, u8),
    /// Insufficiend free space
    #[error("Insufficient space ({0} > {1})")]
    InsufficientSpace(usize, usize),
}

/// Write data helper
pub struct WriteBuffer<B> {
    buffer: B,
    offset: usize,
}

impl<B: AsMut<[u8]>> WriteBuffer<B> {
    pub fn new(buffer: B) -> Self {
        Self { buffer, offset: 0 }
    }

    pub fn write<T: AsRef<[u8]>>(&mut self, data: T) -> Result<()> {
        let data = data.as_ref();
        let buffer = self.buffer.as_mut();
        let free = buffer.len() - self.offset;
        if free < data.len() {
            return Err(Error::InsufficientSpace(data.len(), free));
        }
        buffer[self.offset..self.offset + data.len()].copy_from_slice(data);
        self.offset += data.len();
        Ok(())
    }

    pub fn push(&mut self, data: u8) -> Result<()> {
        self.write(&[data])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct RequestBuffer {
    data: [u8; REQUEST_LEN],
}

impl Default for RequestBuffer {
    fn default() -> Self {
        Self { data: [0u8; _] }
    }
}

impl AsRef<[u8]> for RequestBuffer {
    fn as_ref(&self) -> &[u8] {
        &self.data[..]
    }
}

impl AsMut<[u8]> for RequestBuffer {
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.data[..]
    }
}

impl RequestBuffer {
    pub fn format<R: IsRequest>(data: &R::RequestData) -> Self
    where
        for<'w> WriteBuffer<&'w mut RequestBuffer>: Extend<&'w R::RequestData>,
    {
        let mut buffer = RequestBuffer::default();
        let mut writer = WriteBuffer::new(&mut buffer);
        writer.push(R::REQUEST_TYPE as _);
        writer.extend([data]);
        buffer
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResponseBuffer {
    data: [u8; RESPONSE_LEN],
}

impl Default for ResponseBuffer {
    fn default() -> Self {
        Self { data: [0u8; _] }
    }
}

impl AsRef<[u8]> for ResponseBuffer {
    fn as_ref(&self) -> &[u8] {
        &self.data[..]
    }
}

impl AsMut<[u8]> for ResponseBuffer {
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.data[..]
    }
}

impl ResponseBuffer {
    pub fn parse<R: IsRequest>(&self, max_len: Option<usize>) -> Result<R::ResponseData>
    where
        for<'r> R::ResponseData: TryFrom<&'r [u8], Error = Error>,
    {
        let len = max_len
            .map(|max_len| max_len.min(RESPONSE_LEN))
            .unwrap_or(RESPONSE_LEN);

        let data = &self.data[..len];

        if data.len() < 1 {
            return Err(Error::InsufficientData(DataType::Response, data.len(), 1));
        }

        if let Status::Error(code) = data[0].into() {
            return Err(Error::BadStatus(code));
        }

        Ok(data[1..].try_into()?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanDuty {
    pub fan: Fan,
    pub duty: Percents,
}

impl<'i> TryFrom<&'i [u8]> for FanDuty {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < 2 {
            return Err(Error::InsufficientData(DataType::FanDuty, value.len(), 2));
        }
        Ok(FanDuty {
            fan: value[0].try_into()?,
            duty: value[1..].try_into()?,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i FanDuty> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i FanDuty>>(&mut self, iter: T) {
        for FanDuty { fan, duty } in iter {
            self.push((*fan).into());
            self.push((*duty).into());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanProfile {
    pub fan: Fan,
    pub sensor: Thermistor,
    pub temps: [CentiCelsius; SETPOINTS],
    pub rpms: [Rpm; SETPOINTS],
}

impl<'i> TryFrom<&'i [u8]> for FanProfile {
    type Error = Error;

    fn try_from(input: &'i [u8]) -> Result<Self> {
        if input.len() < 14 {
            return Err(Error::InsufficientData(
                DataType::FanProfile,
                input.len(),
                14,
            ));
        }

        let fan = input[0].try_into()?;
        let sensor = input[1].try_into()?;

        let mut input = &input[2..];

        let mut temps = [CentiCelsius::MIN; SETPOINTS];
        for temp in &mut temps {
            *temp = input.try_into()?;
            input = &input[size_of::<CentiCelsius>()..];
        }

        let mut rpms = [Rpm::MIN; SETPOINTS];
        for rpm in &mut rpms {
            *rpm = input.try_into()?;
            input = &input[size_of::<Rpm>()..];
        }

        Ok(FanProfile {
            fan,
            sensor,
            temps,
            rpms,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i FanProfile> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i FanProfile>>(&mut self, iter: T) {
        for FanProfile {
            fan,
            sensor,
            temps,
            rpms,
        } in iter
        {
            self.push((*fan).into());
            self.push((*sensor).into());
            self.extend(temps);
            self.extend(rpms);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanModeVal {
    pub fan: Fan,
    pub mode: FanMode,
}

impl<'i> TryFrom<&'i [u8]> for FanModeVal {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < 2 {
            return Err(Error::InsufficientData(DataType::FanMode, value.len(), 2));
        }
        Ok(FanModeVal {
            fan: value[0].try_into()?,
            mode: value[1].try_into()?,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i FanModeVal> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i FanModeVal>>(&mut self, iter: T) {
        for FanModeVal { fan, mode } in iter {
            self.push((*fan).into());
            self.push(*mode as _);
        }
    }
}

macro_rules! requests {
    ($($(#[$($request_meta:meta)*])* $request_id:ident = $request_code:literal => $request_name:literal : $request_data:ident => $response_data:ident;)*) => {
        /// Request types
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum RequestType {
            $($(#[$($request_meta:meta)*])* $request_id = $request_code,)*
        }

        impl AsRef<str> for RequestType {
            fn as_ref(&self) -> &'static str {
                match self {
                    $(Self::$request_id => $request_name,)*
                }
            }
        }

        impl Display for RequestType {
            fn fmt(&self, f: &mut Formatter) -> FmtResult {
                self.as_ref().fmt(f)
            }
        }

        impl TryFrom<u8> for RequestType {
            type Error = Error;

            fn try_from(value: u8) -> Result<Self> {
                Ok(match value {
                    $($request_code => Self::$request_id,)*
                    _ => return Err(Error::UnknownEnumValue(EnumType::RequestType, value)),
                })
            }
        }

        $(
            $(#[$($request_meta:meta)*])*
            #[derive(Debug, Clone)]
            pub struct $request_id;

           impl IsRequest for $request_id {
               type RequestData = $request_data;
               type ResponseData = $response_data;
               const REQUEST_TYPE: RequestType = RequestType::$request_id;
           }
        )*
    };
}

requests! {
    GetFirmware = 0x02 => "get firmware": NoData => FirmwareVersion;
    GetBootloader = 0x06 => "get bootloader": NoData => BootloaderVersion;
    GetThermistorsPresence = 0x10 => "get thermistors presence": NoData => ThermistorsPresence;
    GetThermistorTemperature = 0x11 => "get temperature": Thermistor => ThermistorTemperature;
    GetRailVoltage = 0x12 => "get voltage": VoltageRail => RailVoltage;
    GetFanModes = 0x20 => "get fan modes": NoData => FanModes;
    GetFanRpm = 0x21 => "get fan RPM": Fan => FanRpm;
    SetFanDuty = 0x23 => "set fan duty": FanDuty => NoData;
    SetFanProfile = 0x25 => "set fan profile": FanProfile => NoData;
    SetFanMode = 0x28 => "set fan mode": FanModeVal => NoData;
    LedCommit = 0x33 => "LED commit": NoData => NoData;
    BeginLedEffect = 0x34 => "begin LED effect": Led => NoData;
    SetLedEffect = 0x35 => "set LED effect": LedEffect => NoData;
    ResetLedChannel = 0x37 => "reset LED channel": Led => NoData;
    SetLedChannelState = 0x38 => "set LED channel state": LedChannelState => NoData;
}

macro_rules! channel_types {
    ($($(#[$($type_meta:meta)*])* $type_id:ident: $value_type:ty [..=$value_max:ident];)*) => {
        $(
            $(#[$($type_meta)*])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            #[repr(transparent)]
            pub struct $type_id {
                value: $value_type,
            }

            impl From<$type_id> for $value_type {
                fn from(value: $type_id) -> Self {
                    value.value
                }
            }

            impl TryFrom<$value_type> for $type_id {
                type Error = Error;

                fn try_from(value: $value_type) -> Result<Self> {
                    if value < $value_max as _ {
                        Ok(Self { value })
                    } else {
                        Err(Error::BadChannel(ChannelType::$type_id, value as _))
                    }
                }
            }

            impl<'i, B: AsMut<[u8]>> Extend<&'i $type_id> for WriteBuffer<B> {
                fn extend<T: IntoIterator<Item = &'i $type_id>>(&mut self, iter: T) {
                    for value in iter {
                        self.write(&value.value.to_be_bytes());
                    }
                }
            }
        )*
    };
}

channel_types! {
    Thermistor: u8 [..=THERMISTORS];
    Fan: u8 [..=FANS];
    Led: u8 [..=LEDS];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoData;

impl TryFrom<&[u8]> for NoData {
    type Error = Error;

    fn try_from(_value: &[u8]) -> Result<Self> {
        Ok(Self)
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i NoData> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i NoData>>(&mut self, _iter: T) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FanMode {
    Disconnected = 0x00,
    Dc = 0x01,
    Pwm = 0x02,
}

impl TryFrom<u8> for FanMode {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0x00 => Self::Disconnected,
            0x01 => Self::Dc,
            0x02 => Self::Pwm,
            _ => return Err(Error::UnknownEnumValue(EnumType::FanMode, value)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum VoltageRail {
    _12V = 0,
    _5V = 1,
    _3V3 = 2,
}

impl TryFrom<u8> for VoltageRail {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0 => Self::_12V,
            1 => Self::_5V,
            2 => Self::_3V3,
            _ => return Err(Error::UnknownEnumValue(EnumType::VoltageRail, value)),
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i VoltageRail> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i VoltageRail>>(&mut self, iter: T) {
        for rail in iter {
            self.push(*rail as u8);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LedEffectMode {
    Rainbow = 0x00,
    ColorShift = 0x01,
    ColorPulse = 0x02,
    ColorWave = 0x03,
    Fixed = 0x04,
    Visor = 0x06,
    Marquee = 0x07,
    Blink = 0x08,
    Sequential = 0x09,
    Rainbow2 = 0x0A,
}

impl TryFrom<u8> for LedEffectMode {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0x00 => Self::Rainbow,
            0x01 => Self::ColorShift,
            0x02 => Self::ColorPulse,
            0x03 => Self::ColorWave,
            0x04 => Self::Fixed,
            0x06 => Self::Visor,
            0x07 => Self::Marquee,
            0x08 => Self::Blink,
            0x09 => Self::Sequential,
            0x0A => Self::Rainbow2,
            _ => return Err(Error::UnknownEnumValue(EnumType::LedEffectMode, value)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LedSpeed {
    Fast = 0x00,
    Medium = 0x01,
    Slow = 0x02,
}

impl TryFrom<u8> for LedSpeed {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0x00 => Self::Fast,
            0x01 => Self::Medium,
            0x02 => Self::Slow,
            _ => return Err(Error::UnknownEnumValue(EnumType::LedSpeed, value)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LedDirection {
    Backward = 0x00,
    Forward = 0x01,
}

impl TryFrom<u8> for LedDirection {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0x00 => Self::Backward,
            0x01 => Self::Forward,
            _ => return Err(Error::UnknownEnumValue(EnumType::LedDirection, value)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl From<&Color> for [u8; 3] {
    fn from(color: &Color) -> Self {
        [color.r, color.g, color.b]
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i Color> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i Color>>(&mut self, iter: T) {
        for Color { r, g, b } in iter {
            self.push(*r);
            self.push(*g);
            self.push(*b);
        }
    }
}

impl TryFrom<&[u8]> for Color {
    type Error = Error;

    fn try_from(value: &[u8]) -> Result<Self> {
        if value.len() < 3 {
            return Err(Error::InsufficientData(DataType::Color, value.len(), 3));
        }
        Ok(Color {
            r: value[0],
            g: value[1],
            b: value[2],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Status {
    #[default]
    Success,
    Error(u8),
}

impl From<u8> for Status {
    fn from(value: u8) -> Self {
        if value == 0 {
            Status::Success
        } else {
            Status::Error(value)
        }
    }
}

impl From<Status> for u8 {
    fn from(status: Status) -> Self {
        if let Status::Error(code) = status {
            code
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BootloaderVersion {
    pub major: u8,
    pub minor: u8,
}

impl TryFrom<&[u8]> for BootloaderVersion {
    type Error = Error;

    fn try_from(value: &[u8]) -> Result<Self> {
        if value.len() < 2 {
            return Err(Error::InsufficientData(
                DataType::Bootloader,
                value.len(),
                2,
            ));
        }
        Ok(BootloaderVersion {
            major: value[0],
            minor: value[1],
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i BootloaderVersion> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i BootloaderVersion>>(&mut self, iter: T) {
        for BootloaderVersion { major, minor } in iter {
            self.push(*major);
            self.push(*minor);
        }
    }
}

impl Display for BootloaderVersion {
    fn fmt(&self, f: &mut Formatter) -> FmtResult {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FirmwareVersion {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
}

impl TryFrom<&[u8]> for FirmwareVersion {
    type Error = Error;

    fn try_from(value: &[u8]) -> Result<Self> {
        if value.len() < 3 {
            return Err(Error::InsufficientData(DataType::Firmware, value.len(), 3));
        }
        Ok(FirmwareVersion {
            major: value[0],
            minor: value[1],
            patch: value[2],
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i FirmwareVersion> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i FirmwareVersion>>(&mut self, iter: T) {
        for FirmwareVersion {
            major,
            minor,
            patch,
        } in iter
        {
            self.push(*major);
            self.push(*minor);
            self.push(*patch);
        }
    }
}

impl Display for FirmwareVersion {
    fn fmt(&self, f: &mut Formatter) -> FmtResult {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThermistorsPresence {
    connected: [bool; THERMISTORS],
}

impl ThermistorsPresence {
    pub fn is_connected(&self, sensor: &Thermistor) -> bool {
        self.connected[u8::from(*sensor) as usize]
    }
}

impl<'i> TryFrom<&'i [u8]> for ThermistorsPresence {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < THERMISTORS {
            return Err(Error::InsufficientData(
                DataType::ThermistorsPresence,
                value.len(),
                THERMISTORS as _,
            ));
        }
        Ok(ThermistorsPresence {
            connected: [value[0] != 0, value[1] != 0, value[2] != 0, value[3] != 0],
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i ThermistorsPresence> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i ThermistorsPresence>>(&mut self, iter: T) {
        for ThermistorsPresence { connected } in iter {
            for state in connected {
                self.push(if *state { 1 } else { 0 });
            }
        }
    }
}

macro_rules! value_types {
    ($($(#[$($type_meta:meta)*])* $type_id:ident: $val_type:ty [$val_min:literal ..= $val_max:literal, $value_scale:literal];)*) => {
        $(
            $(#[$($type_meta)*])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            #[repr(transparent)]
            pub struct $type_id {
                value: $val_type,
            }

            impl $type_id {
                pub const MIN: $type_id = $type_id { value: $val_min };
                pub const MAX: $type_id = $type_id { value: $val_max };
            }

            impl From<$type_id> for $val_type {
                fn from(value: $type_id) -> Self {
                    value.value
                }
            }

            impl TryFrom<&[u8]> for $type_id {
                type Error = Error;

                fn try_from(value: &[u8]) -> Result<Self> {
                    let value = if let Some((value, _)) = value.split_first_chunk() {
                        <$val_type>::from_be_bytes(*value)
                    } else {
                        return Err(Error::InsufficientData(DataType::$type_id, value.len(), size_of::<$val_type>() as _));
                    };
                    if value > $val_max {
                        return Err(Error::BadValue(ValueType::$type_id, value as _));
                    }
                    Ok(Self { value })
                }
            }

            impl<'i, B: AsMut<[u8]>> Extend<&'i $type_id> for WriteBuffer<B> {
                fn extend<T: IntoIterator<Item = &'i $type_id>>(&mut self, iter: T) {
                    for value in iter {
                        self.write(&value.value.to_be_bytes());
                    }
                }
            }

            impl From<$type_id> for f32 {
                fn from(value: $type_id) -> Self {
                    value.value as f32 * $value_scale
                }
            }

            impl From<f32> for $type_id {
                fn from(value: f32) -> Self {
                    Self { value: (value * (1.0 / $value_scale)) as _ }
                }
            }

            impl From<$type_id> for f64 {
                fn from(value: $type_id) -> Self {
                    value.value as f64 * $value_scale
                }
            }

            impl From<f64> for $type_id {
                fn from(value: f64) -> Self {
                    Self { value: (value * (1.0 / $value_scale)) as _ }
                }
            }
        )*
    };
}

value_types! {
    Percents: u8 [0..=100, 1.0];
    Rpm: u16 [0..=60000, 1.0];
    CentiCelsius: u16 [0..=20000, 0.01];
    CentiVolts: u16 [0..=2000, 0.01];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThermistorTemperature {
    pub sensor: Thermistor,
    pub temperature: CentiCelsius,
}

impl<'i> TryFrom<&'i [u8]> for ThermistorTemperature {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < 3 {
            return Err(Error::InsufficientData(
                DataType::ThermistorTemperature,
                value.len(),
                3,
            ));
        }
        Ok(Self {
            sensor: value[0].try_into()?,
            temperature: value[1..].try_into()?,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i ThermistorTemperature> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i ThermistorTemperature>>(&mut self, iter: T) {
        for ThermistorTemperature {
            sensor,
            temperature,
        } in iter
        {
            self.push((*sensor).into());
            self.extend([temperature]);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RailVoltage {
    pub rail: VoltageRail,
    pub voltage: CentiVolts,
}

impl<'i> TryFrom<&'i [u8]> for RailVoltage {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < 3 {
            return Err(Error::InsufficientData(
                DataType::RailVoltage,
                value.len(),
                3,
            ));
        }
        Ok(Self {
            rail: value[0].try_into()?,
            voltage: value[1..].try_into()?,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i RailVoltage> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i RailVoltage>>(&mut self, iter: T) {
        for RailVoltage { rail, voltage } in iter {
            self.push(*rail as u8);
            self.extend([voltage]);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanModes {
    pub modes: [FanMode; FANS],
}

impl<'i> TryFrom<&'i [u8]> for FanModes {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < FANS {
            return Err(Error::InsufficientData(
                DataType::FanMode,
                value.len(),
                FANS as _,
            ));
        }
        Ok(FanModes {
            modes: [
                value[0].try_into()?,
                value[1].try_into()?,
                value[2].try_into()?,
                value[3].try_into()?,
                value[4].try_into()?,
                value[5].try_into()?,
            ],
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i FanModes> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i FanModes>>(&mut self, iter: T) {
        for FanModes { modes } in iter {
            for &mode in modes {
                self.push(mode as u8);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanRpm {
    pub fan: Fan,
    pub rpm: Rpm,
}

impl<'i> TryFrom<&'i [u8]> for FanRpm {
    type Error = Error;

    fn try_from(value: &'i [u8]) -> Result<Self> {
        if value.len() < 3 {
            return Err(Error::InsufficientData(DataType::FanRpm, value.len(), 3));
        }
        Ok(FanRpm {
            fan: value[0].try_into()?,
            rpm: value[1..].try_into()?,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i FanRpm> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i FanRpm>>(&mut self, iter: T) {
        for FanRpm { fan, rpm } in iter {
            self.push((*fan).into());
            self.extend([rpm]);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedChannelState {
    pub channel: u8,
    pub state: u8,
}

impl TryFrom<&[u8]> for LedChannelState {
    type Error = Error;

    fn try_from(data: &[u8]) -> Result<Self> {
        if data.len() < 2 {
            return Err(Error::InsufficientData(
                DataType::LedChannelState,
                data.len(),
                2,
            ));
        }
        Ok(LedChannelState {
            channel: data[0],
            state: data[1],
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i LedChannelState> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i LedChannelState>>(&mut self, iter: T) {
        for LedChannelState { channel, state } in iter {
            self.push(*channel);
            self.push(*state);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedEffect {
    pub channel: u8,
    pub start_led: u8,
    pub num_leds: u8,
    pub mode: LedEffectMode,
    pub speed: LedSpeed,
    pub direction: LedDirection,
    pub random_colors: bool,
    pub colors: Vec<Color>,
}

impl TryFrom<&[u8]> for LedEffect {
    type Error = Error;

    fn try_from(data: &[u8]) -> Result<Self> {
        if data.len() < 2 {
            return Err(Error::InsufficientData(DataType::LedEffect, data.len(), 2));
        }
        Ok(LedEffect {
            channel: data[0],
            start_led: data[1],
            num_leds: data[2],
            mode: data[3].try_into()?,
            speed: data[4].try_into()?,
            direction: data[5].try_into()?,
            random_colors: data[6] != 0,
            colors: data[7..]
                .chunks(3)
                .map(Color::try_from)
                .collect::<Result<Vec<_>>>()?,
        })
    }
}

impl<'i, B: AsMut<[u8]>> Extend<&'i LedEffect> for WriteBuffer<B> {
    fn extend<T: IntoIterator<Item = &'i LedEffect>>(&mut self, iter: T) {
        for LedEffect {
            channel,
            start_led,
            num_leds,
            mode,
            speed,
            direction,
            random_colors,
            colors,
        } in iter
        {
            self.push(*channel);
            self.push(*start_led);
            self.push(*num_leds);
            self.push(*mode as u8);
            self.push(*speed as u8);
            self.push(*direction as u8);
            self.push(if *random_colors { 1 } else { 0 });
            self.push(0xFF);
            self.extend(colors);
        }
    }
}
