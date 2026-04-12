use core::{
    fmt::{Display, Formatter, Result as FmtResult},
    mem::size_of,
};

pub const REQUEST_LEN: usize = 64;
pub const RESPONSE_LEN: usize = 16;

/// Number of fans
pub const FANS: usize = 6;
/// Number of LED channels
pub const LED_CHS: usize = 2;
/// Number of LEDs in stripe
pub const LEDS: usize = 204;
/// Number of thermistors
pub const THERMISTORS: usize = 4;
/// Number of setpoints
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
        Operation => "operation",
    }
    ChannelType {
        Thermistor => "thermistor",
        Fan => "fan",
        LedCh => "LED channel",
        Led => "LED",
    }
    ValueType {
        CentiCelsius => "centi celsius",
        MilliVolts => "centi volts",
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
    #[error("Insufficient data ({0} < {1})")]
    InsufficientData(usize, usize),
    /// Insufficiend free space
    #[error("Insufficient space ({0} > {1})")]
    InsufficientSpace(usize, usize),
}

pub trait ValueGet: Sized {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self>;
}

pub trait ValuePut {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()>;
}

macro_rules! io_impls {
    (bytes: $($type:ident;)*) => {
        $(
            impl ValueGet for $type {
                fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
                    let mut bytes = [0u8; size_of::<Self>()];
                    buffer.read(&mut bytes)?;
                    Ok(Self::from_be_bytes(bytes))
                }
            }

            impl ValuePut for $type {
                fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
                    buffer.write(&self.to_be_bytes())
                }
            }
        )*
    };

    (inner[$field_id:ident: $field_type:ident]: $($type:ident;)*) => {
        $(
            impl ValueGet for $type {
                fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
                    Ok(Self { $field_id: <$field_type>::get(buffer)? })
                }
            }

            impl ValuePut for $type {
                fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
                    self.$field_id.put(buffer)
                }
            }
        )*
    };
}

io_impls! {
    bytes: u8; u16;
}

/// Read data helper
pub struct ReadBuffer<B> {
    buffer: B,
    offset: usize,
}

impl<B: AsRef<[u8]>> ReadBuffer<B> {
    pub fn new(buffer: B) -> Self {
        Self { buffer, offset: 0 }
    }

    pub fn read<T: AsMut<[u8]>>(&mut self, mut data: T) -> Result<()> {
        let data = data.as_mut();
        let buffer = self.buffer.as_ref();
        let awail = buffer.len() - self.offset;
        if awail < data.len() {
            return Err(Error::InsufficientData(data.len(), awail as _));
        }
        data.copy_from_slice(&buffer[self.offset..self.offset + data.len()]);
        self.offset += data.len();
        Ok(())
    }

    pub fn get<T: ValueGet>(&mut self) -> Result<T> {
        T::get(self)
    }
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

    pub fn put<T: ValuePut>(&mut self, data: T) -> Result<()> {
        data.put(self)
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
    pub fn format<R: IsRequest>(data: &R::RequestData) -> Result<Self>
    where
        R::RequestData: ValuePut,
    {
        let mut buffer = RequestBuffer::default();
        let mut writer = WriteBuffer::new(&mut buffer);
        writer.put(R::REQUEST_TYPE as u8)?;
        data.put(&mut writer)?;
        Ok(buffer)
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
        R::ResponseData: ValueGet,
    {
        let len = max_len
            .map(|max_len| max_len.min(RESPONSE_LEN))
            .unwrap_or(RESPONSE_LEN);

        let data = &self.data[..len];
        let mut reader = ReadBuffer::new(&data);

        let status = Status::get(&mut reader)?;

        if let Status::Error(code) = status {
            return Err(Error::BadStatus(code));
        }

        R::ResponseData::get(&mut reader)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanDuty {
    pub fan: Fan,
    pub duty: Percents,
}

impl ValueGet for FanDuty {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        Ok(FanDuty {
            fan: buffer.get()?,
            duty: buffer.get()?,
        })
    }
}

impl ValuePut for FanDuty {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        buffer.put(self.fan)?;
        buffer.put(self.duty)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanProfile {
    pub fan: Fan,
    pub sensor: Thermistor,
    pub temps: [CentiCelsius; SETPOINTS],
    pub rpms: [Rpm; SETPOINTS],
}

impl ValueGet for FanProfile {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let fan = Fan::get(buffer)?;
        let sensor = Thermistor::get(buffer)?;

        let mut temps = [CentiCelsius::MIN; SETPOINTS];
        for temp in &mut temps {
            *temp = CentiCelsius::get(buffer)?;
        }

        let mut rpms = [Rpm::MIN; SETPOINTS];
        for rpm in &mut rpms {
            *rpm = Rpm::get(buffer)?;
        }

        Ok(FanProfile {
            fan,
            sensor,
            temps,
            rpms,
        })
    }
}

impl ValuePut for FanProfile {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        self.fan.put(buffer)?;
        self.sensor.put(buffer)?;
        for temp in &self.temps {
            temp.put(buffer)?;
        }
        for rpm in &self.rpms {
            rpm.put(buffer)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanModeVal {
    pub fan: Fan,
    pub mode: FanMode,
}

impl ValueGet for FanModeVal {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let fan = buffer.get()?;
        let mode = buffer.get()?;
        Ok(FanModeVal { fan, mode })
    }
}

impl ValuePut for FanModeVal {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        buffer.put(self.fan)?;
        buffer.put(self.mode)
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
    GetThermistorTemperature = 0x11 => "get temperature": Thermistor => CentiCelsius;
    GetRailVoltage = 0x12 => "get voltage": VoltageRail => MilliVolts;
    GetFanModes = 0x20 => "get fan modes": NoData => FanModes;
    GetFanRpm = 0x21 => "get fan RPM": Fan => Rpm;
    SetFanDuty = 0x23 => "set fan duty": FanDuty => NoData;
    SetFanProfile = 0x25 => "set fan profile": FanProfile => NoData;
    SetFanMode = 0x28 => "set fan mode": FanModeVal => NoData;
    LedCommit = 0x33 => "LED commit": Operation => NoData;
    BeginLedEffect = 0x34 => "begin LED effect": LedCh => NoData;
    SetLedEffect = 0x35 => "set LED effect": LedEffect => NoData;
    ResetLedChannel = 0x37 => "reset LED channel": LedCh => NoData;
    SetLedChannelState = 0x38 => "set LED channel state": LedChannelState => NoData;
}

macro_rules! channel_types {
    ($($(#[$($type_meta:meta)*])* $type_id:ident: $val_type:ty [..$val_num:ident];)*) => {
        $(
            $(#[$($type_meta)*])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            #[repr(transparent)]
            pub struct $type_id {
                value: $val_type,
            }

            impl $type_id {
                pub const MIN: $type_id = $type_id { value: 0 };
                pub const MAX: $type_id = $type_id { value: ($val_num - 1) as _ };
            }

            impl Iterator for $type_id {
                type Item = Self;

                fn next(&mut self) -> Option<Self> {
                    if self.value < $val_num as _ {
                        let prev = *self;
                        self.value += 1;
                        Some(prev)
                    } else {
                        None
                    }
                }
            }

            impl DoubleEndedIterator for $type_id {
                fn next_back(&mut self) -> Option<Self> {
                    if self.value < $val_num as _ {
                        let prev = *self;
                        if self.value > 0 {
                            self.value -= 1;
                        } else {
                            self.value = $val_num as _;
                        }
                        Some(prev)
                    } else {
                        None
                    }
                }
            }

            impl core::ops::Sub<$type_id> for $type_id {
                type Output = $val_type;
                fn sub(self, other: Self) -> Self::Output {
                    if self.value > other.value {
                        self.value - other.value
                    } else {
                        0
                    }
                }
            }

            impl From<$type_id> for $val_type {
                fn from(value: $type_id) -> Self {
                    value.value
                }
            }

            impl From<$type_id> for u32 {
                fn from(value: $type_id) -> Self {
                    value.value as _
                }
            }

            impl From<$type_id> for usize {
                fn from(value: $type_id) -> Self {
                    value.value as _
                }
            }

            impl TryFrom<$val_type> for $type_id {
                type Error = Error;

                fn try_from(value: $val_type) -> Result<Self> {
                    if value < $val_num as _ {
                        Ok(Self { value })
                    } else {
                        Err(Error::BadChannel(ChannelType::$type_id, value as _))
                    }
                }
            }

            impl TryFrom<u32> for $type_id {
                type Error = Error;

                fn try_from(value: u32) -> Result<Self> {
                    if value < $val_num as _ {
                        Ok(Self { value: value as _ })
                    } else {
                        Err(Error::BadChannel(ChannelType::$type_id, value as _))
                    }
                }
            }

            impl TryFrom<usize> for $type_id {
                type Error = Error;

                fn try_from(value: usize) -> Result<Self> {
                    if value < $val_num as _ {
                        Ok(Self { value: value as _ })
                    } else {
                        Err(Error::BadChannel(ChannelType::$type_id, value as _))
                    }
                }
            }

            impl ValueGet for $type_id {
                fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
                    <$val_type>::get(buffer).and_then(Self::try_from)
                }
            }

            impl ValuePut for $type_id {
                fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
                    self.value.put(buffer)
                }
            }
        )*
    };
}

channel_types! {
    Thermistor: u8 [..THERMISTORS];
    Fan: u8 [..FANS];
    LedCh: u8 [..LED_CHS];
    Led: u8 [..LEDS];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoData;

impl ValueGet for NoData {
    fn get<B: AsRef<[u8]>>(_buffer: &mut ReadBuffer<B>) -> Result<Self> {
        Ok(NoData)
    }
}

impl ValuePut for NoData {
    fn put<B: AsMut<[u8]>>(&self, _buffer: &mut WriteBuffer<B>) -> Result<()> {
        Ok(())
    }
}

macro_rules! enum_types {
    ($($(#[$($type_meta:meta)*])* $type_id:ident { $($(#[$($var_meta:meta)*])* $var_id:ident = $var_code:literal,)* })*) => {
        $(
            $(#[$($type_meta)*])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            #[repr(u8)]
            pub enum $type_id {
                $($(#[$($var_meta)*])* $var_id = $var_code,)*
            }

            impl $type_id {
                #[allow(dead_code)]
                pub const ALL: &[$type_id] = &[$($type_id::$var_id,)*];
            }

            impl TryFrom<u8> for $type_id {
                type Error = Error;

                fn try_from(value: u8) -> Result<Self> {
                    Ok(match value {
                        $($var_code => Self::$var_id,)*
                        _ => return Err(Error::UnknownEnumValue(EnumType::$type_id, value)),
                    })
                }
            }

            impl ValueGet for $type_id {
                fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
                    <u8>::get(buffer).and_then(Self::try_from)
                }
            }

            impl ValuePut for $type_id {
                fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
                    (*self as u8).put(buffer)
                }
            }
        )*
    };
}

enum_types! {
    FanMode {
        Disconnected = 0x00,
        Dc = 0x01,
        Pwm = 0x02,
    }
    VoltageRail {
        _12V = 0,
        _5V = 1,
        _3V3 = 2,
    }
    LedEffectMode {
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
    LedSpeed {
        Fast = 0x00,
        Medium = 0x01,
        Slow = 0x02,
    }
    LedDirection {
        Backward = 0x00,
        Forward = 0x01,
    }
    Operation {
        Commit = 0xff,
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

impl ValueGet for Color {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let r = u8::get(buffer)?;
        let g = u8::get(buffer)?;
        let b = u8::get(buffer)?;
        Ok(Color { r, g, b })
    }
}

impl ValuePut for Color {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        self.r.put(buffer)?;
        self.g.put(buffer)?;
        self.b.put(buffer)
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

impl ValueGet for Status {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        <u8>::get(buffer).map(Status::from)
    }
}

impl ValuePut for Status {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        u8::from(*self).put(buffer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BootloaderVersion {
    pub major: u8,
    pub minor: u8,
}

impl ValueGet for BootloaderVersion {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let major = u8::get(buffer)?;
        let minor = u8::get(buffer)?;
        Ok(BootloaderVersion { major, minor })
    }
}

impl ValuePut for BootloaderVersion {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        self.major.put(buffer)?;
        self.minor.put(buffer)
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

impl ValueGet for FirmwareVersion {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let major = u8::get(buffer)?;
        let minor = u8::get(buffer)?;
        let patch = u8::get(buffer)?;
        Ok(FirmwareVersion {
            major,
            minor,
            patch,
        })
    }
}

impl ValuePut for FirmwareVersion {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        self.major.put(buffer)?;
        self.minor.put(buffer)?;
        self.patch.put(buffer)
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

impl ValueGet for ThermistorsPresence {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let mut connected = [false; THERMISTORS];
        for i in 0..THERMISTORS {
            let state = u8::get(buffer)?;
            connected[i] = state != 0;
        }
        Ok(ThermistorsPresence { connected })
    }
}

impl ValuePut for ThermistorsPresence {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        for state in &self.connected {
            buffer.put(if *state { 1u8 } else { 0 })?;
        }
        Ok(())
    }
}

macro_rules! value_types {
    ($($(#[$($type_meta:meta)*])* $type_id:ident: $val_type:ident [$val_min:literal ..= $val_max:literal, $value_scale:literal];)*) => {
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

            impl TryFrom<$val_type> for $type_id {
                type Error = Error;

                fn try_from(value: $val_type) -> Result<Self> {
                    if value > $val_max {
                        return Err(Error::BadValue(ValueType::$type_id, value as _));
                    }
                    Ok(Self { value })
                }
            }

            impl ValueGet for $type_id {
                fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
                    <$val_type>::get(buffer).and_then(Self::try_from)
                }
            }

            impl ValuePut for $type_id {
                fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
                    self.value.put(buffer)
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
    Rpm: u16 [0..=5000, 1.0];
    CentiCelsius: u16 [0..=20000, 0.01];
    MilliVolts: u16 [0..=20000, 0.001];
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FanModes {
    pub modes: [FanMode; FANS],
}

impl ValueGet for FanModes {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let mut modes = [FanMode::Disconnected; FANS];
        for mode in &mut modes {
            *mode = FanMode::get(buffer)?;
        }
        Ok(FanModes { modes })
    }
}

impl ValuePut for FanModes {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        for mode in &self.modes {
            mode.put(buffer)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedChannelState {
    pub channel: LedCh,
    pub state: bool,
}

impl ValueGet for LedChannelState {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let channel = <_>::get(buffer)?;
        let state = u8::get(buffer)? != 0;
        Ok(LedChannelState { channel, state })
    }
}

impl ValuePut for LedChannelState {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        self.channel.put(buffer)?;
        buffer.put(if self.state { 1u8 } else { 0 })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedEffect {
    pub channel: LedCh,
    pub start_led: Led,
    pub num_leds: u8,
    pub mode: LedEffectMode,
    pub speed: LedSpeed,
    pub direction: LedDirection,
    pub random_colors: bool,
    pub colors: Vec<Color>,
}

impl ValueGet for LedEffect {
    fn get<B: AsRef<[u8]>>(buffer: &mut ReadBuffer<B>) -> Result<Self> {
        let channel = <_>::get(buffer)?;
        let start_led = <_>::get(buffer)?;
        let num_leds = <_>::get(buffer)?;
        let mode = <_>::get(buffer)?;
        let speed = <_>::get(buffer)?;
        let direction = <_>::get(buffer)?;
        let random_colors = u8::get(buffer)? != 0;

        let _ = Operation::get(buffer)?;
        let mut colors = Vec::new();
        for _ in 0..0xff {
            colors.push(Color::get(buffer)?);
        }

        Ok(LedEffect {
            channel,
            start_led,
            num_leds,
            mode,
            speed,
            direction,
            random_colors,
            colors,
        })
    }
}

impl ValuePut for LedEffect {
    fn put<B: AsMut<[u8]>>(&self, buffer: &mut WriteBuffer<B>) -> Result<()> {
        self.channel.put(buffer)?;
        self.start_led.put(buffer)?;
        self.num_leds.put(buffer)?;
        self.mode.put(buffer)?;
        self.speed.put(buffer)?;
        self.direction.put(buffer)?;
        buffer.put(if self.random_colors { 1u8 } else { 0 })?;
        //(self.colors.len() as u8).put(buffer)?;
        0xffu8.put(buffer)?;
        for color in &self.colors {
            color.put(buffer)?;
        }
        Ok(())
    }
}
