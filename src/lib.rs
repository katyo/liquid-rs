mod proto;

pub use proto::{
    BootloaderVersion, CentiCelsius, Color, FANS, Fan, FanMode, FanModes, FirmwareVersion, LEDS,
    Led, LedCh, LedDirection, LedEffectMode, LedSpeed, MilliVolts, Percents, Rpm, SETPOINTS,
    THERMISTORS, Thermistor, ThermistorsPresence, VoltageRail,
};

use async_hid::{AsyncHidRead, AsyncHidWrite, Device, DeviceReaderWriter, HidBackend, HidError};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Bound, RangeBounds};
use futures_lite::StreamExt;
use log::*;
use proto::{
    BeginLedEffect, FanDuty, FanModeVal, FanProfile, GetBootloader, GetFanModes, GetFanRpm,
    GetFirmware, GetRailVoltage, GetThermistorTemperature, GetThermistorsPresence, IsRequest,
    LedChannelState, LedCommit, LedEffect, NoData, Operation, RequestBuffer, ResetLedChannel,
    ResponseBuffer, SetFanDuty, SetFanMode, SetFanProfile, SetLedChannelState, SetLedEffect,
    ValueGet, ValuePut,
};
use std::collections::HashMap as Map;

/// Result type
pub type Result<T, E = Error> = core::result::Result<T, E>;

/// Error type
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// HID error
    #[error("HID error: {0}")]
    Hid(#[from] HidError),
    /// Protocol error
    #[error("Protocol error: {0}")]
    Proto(#[from] proto::Error),
    /// Device not found
    #[error("Device not found")]
    DeviceNotFound,
    /// Unsupported device
    #[error("Unsupported device ({0})")]
    UnsupportedDevice(MatchIds),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchIds {
    vendor_id: u16,
    product_id: u16,
    usage_page: u16,
    usage_id: u16,
}

impl MatchIds {
    pub fn matches(&self, device: &Device) -> bool {
        device.matches(
            self.usage_page,
            self.usage_id,
            self.vendor_id,
            self.product_id,
        )
    }
}

impl Display for MatchIds {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(
            f,
            "vendor/product: {:#04x}/{:#04x}, usage page/id: {:#04x}/{:#04x}",
            self.vendor_id, self.product_id, self.usage_page, self.usage_id
        )
    }
}

pub struct Handle {
    inner: DeviceReaderWriter,
}

impl Handle {
    const MATCH_IDS: MatchIds = MatchIds {
        vendor_id: 0x1b1c,
        product_id: 0x0c10,
        usage_page: 0x0084,
        usage_id: 0x0052,
    };

    /// Try open specified device
    pub async fn open_device(device: &Device) -> Result<Self> {
        if !Self::MATCH_IDS.matches(device) {
            return Err(Error::UnsupportedDevice(Self::MATCH_IDS));
        }

        let inner = device.open().await?;

        Ok(Self { inner })
    }

    /// Try open first matched device
    pub async fn open() -> Result<Self> {
        Self::open_matched(None::<&str>).await
    }

    /// Try open first matched device with specified serial number
    pub async fn open_serial(serial: impl AsRef<str>) -> Result<Self> {
        Self::open_matched(Some(serial)).await
    }

    async fn open_matched(serial: Option<impl AsRef<str>>) -> Result<Self> {
        let backend = HidBackend::default();

        let mut devices = backend.enumerate().await?;

        while let Some(device) = devices.next().await {
            if let Some(needed_serial) = &serial {
                if !device
                    .serial_number
                    .as_ref()
                    .map(|serial| needed_serial.as_ref() == serial)
                    .unwrap_or_default()
                {
                    continue;
                }
            }
            println!("Try device: {device:x?}");
            let res = Self::open_device(&device).await;
            return match res {
                Ok(handle) => Ok(handle),
                Err(Error::UnsupportedDevice(..)) => continue,
                Err(error) => Err(error),
            };
        }

        Err(Error::DeviceNotFound)
    }

    async fn make_request<R: IsRequest>(&mut self, data: &R::RequestData) -> Result<R::ResponseData>
    where
        R::RequestData: ValuePut,
        R::ResponseData: ValueGet,
    {
        let req_buf = RequestBuffer::format::<R>(data)?;
        trace!("RawReq: {req_buf:?}");
        self.inner.write_output_report(req_buf.as_ref()).await?;
        let mut res_buf = ResponseBuffer::default();
        let res_len = self.inner.read_input_report(res_buf.as_mut()).await?;
        trace!("RawRes: {res_buf:?}");
        Ok(res_buf.parse::<R>(Some(res_len))?)
    }

    /// Get firmware version
    pub async fn firmware_version(&mut self) -> Result<FirmwareVersion> {
        self.make_request::<GetFirmware>(&NoData).await
    }

    /// Get bootloader version
    pub async fn bootloader_version(&mut self) -> Result<BootloaderVersion> {
        self.make_request::<GetBootloader>(&NoData).await
    }

    /// Get thermistor presence
    pub async fn thermistors_presence(&mut self) -> Result<ThermistorsPresence> {
        self.make_request::<GetThermistorsPresence>(&NoData).await
    }

    /// Get thermistor temperature
    pub async fn thermistor_temperature(&mut self, sensor: &Thermistor) -> Result<CentiCelsius> {
        self.make_request::<GetThermistorTemperature>(&sensor).await
        //.map(|value| value.temperature)
    }

    /// Get all thermistors temperatures
    pub async fn thermistor_temperatures(&mut self) -> Result<Map<Thermistor, CentiCelsius>> {
        let pres = self.thermistors_presence().await?;
        let mut values = Map::default();
        for sensor in Thermistor::MIN {
            if pres.is_connected(&sensor) {
                let value = self.thermistor_temperature(&sensor).await?;
                values.insert(sensor, value);
            }
        }
        Ok(values)
    }

    /// Get voltage readings
    pub async fn rail_voltage(&mut self, rail: &VoltageRail) -> Result<MilliVolts> {
        self.make_request::<GetRailVoltage>(rail).await
    }

    /// Get all rail voltages
    pub async fn rail_voltages(&mut self) -> Result<Map<VoltageRail, MilliVolts>> {
        let mut values = Map::default();
        for rail in VoltageRail::ALL {
            let value = self.rail_voltage(&rail).await?;
            values.insert(*rail, value);
        }
        Ok(values)
    }

    /// Set fan duty for a specific fan
    pub async fn set_fan_duty(&mut self, fan: &Fan, duty: &Percents) -> Result<()> {
        self.make_request::<SetFanDuty>(&FanDuty {
            fan: *fan,
            duty: *duty,
        })
        .await
        .map(|_| ())
    }

    /// Get fan RPM
    pub async fn fan_rpm(&mut self, fan: &Fan) -> Result<Rpm> {
        self.make_request::<GetFanRpm>(fan).await
    }

    /// Get all fan RPMs
    pub async fn fan_rpms(&mut self) -> Result<Map<Fan, Rpm>> {
        let mut values = Map::default();
        for fan in Fan::MIN {
            let value = self.fan_rpm(&fan).await?;
            values.insert(fan, value);
        }
        Ok(values)
    }

    /// Get fan modes
    pub async fn fan_modes(&mut self) -> Result<FanModes> {
        self.make_request::<GetFanModes>(&NoData).await
    }

    /// Set fan mode
    pub async fn set_fan_mode(&mut self, fan: &Fan, mode: &FanMode) -> Result<()> {
        self.make_request::<SetFanMode>(&FanModeVal {
            fan: *fan,
            mode: *mode,
        })
        .await
        .map(|_| ())
    }

    /// Set fan profile
    pub async fn set_fan_profile(
        &mut self,
        fan: &Fan,
        sensor: &Thermistor,
        setpoints: impl IntoIterator<Item = (CentiCelsius, Rpm)>,
    ) -> Result<()> {
        let mut temps = [CentiCelsius::MIN; SETPOINTS];
        let mut rpms = [Rpm::MIN; SETPOINTS];
        for (index, (temp, rpm)) in setpoints.into_iter().enumerate() {
            if index >= SETPOINTS {
                break;
            }
            temps[index] = temp;
            rpms[index] = rpm;
        }
        self.make_request::<SetFanProfile>(&FanProfile {
            fan: *fan,
            sensor: *sensor,
            temps,
            rpms,
        })
        .await
        .map(|_| ())
    }

    /// LED commit
    pub async fn led_commit(&mut self) -> Result<()> {
        self.make_request::<LedCommit>(&Operation::Commit)
            .await
            .map(|_| ())
    }

    /// Begin LED effect
    pub async fn begin_led_effect(&mut self, channel: LedCh) -> Result<()> {
        self.make_request::<BeginLedEffect>(&channel)
            .await
            .map(|_| ())
    }

    /// Set LED effect
    pub async fn set_led_effect(
        &mut self,
        channel: LedCh,
        leds: impl RangeBounds<Led>,
        mode: LedEffectMode,
        speed: LedSpeed,
        direction: LedDirection,
        random_colors: bool,
        colors: impl IntoIterator<Item = Color>,
    ) -> Result<()> {
        let start_led = match leds.start_bound() {
            Bound::Included(led) => *led,
            Bound::Excluded(led) => led.clone().next_back().unwrap_or(Led::MIN),
            Bound::Unbounded => Led::MIN,
        };
        let end_led = match leds.end_bound() {
            Bound::Included(led) => *led,
            Bound::Excluded(led) => led.clone().next_back().unwrap_or(*led),
            Bound::Unbounded => Led::MAX,
        };
        let num_leds = end_led - start_led;
        self.make_request::<SetLedEffect>(&LedEffect {
            channel,
            start_led,
            num_leds,
            mode,
            speed,
            direction,
            random_colors,
            colors: colors.into_iter().collect(),
        })
        .await
        .map(|_| ())
    }

    /// Reset LED channel
    pub async fn reset_led_channel(&mut self, channel: LedCh) -> Result<()> {
        self.make_request::<ResetLedChannel>(&channel)
            .await
            .map(|_| ())
    }

    /// Set LED channel state
    pub async fn set_led_channel_state(&mut self, channel: LedCh, state: bool) -> Result<()> {
        self.make_request::<SetLedChannelState>(&LedChannelState { channel, state })
            .await
            .map(|_| ())
    }
}
