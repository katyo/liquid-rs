mod proto;

pub use proto::{
    BootloaderVersion, CentiCelsius, CentiVolts, Color, FANS, Fan, FanMode, FanModes,
    FirmwareVersion, LEDS, Led, LedDirection, LedEffectMode, LedSpeed, Percents, Rpm, SETPOINTS,
    THERMISTORS, Thermistor, ThermistorsPresence, VoltageRail,
};

use async_hid::{AsyncHidRead, AsyncHidWrite, Device, DeviceReaderWriter, HidBackend, HidError};
use core::fmt::{Display, Formatter, Result as FmtResult};
use futures_lite::StreamExt;
use log::*;
use proto::{
    FanDuty, FanModeVal, FanProfile, GetBootloader, GetFanModes, GetFanRpm, GetFirmware,
    GetRailVoltage, GetThermistorTemperature, GetThermistorsPresence, IsRequest, NoData,
    RequestBuffer, ResponseBuffer, SetFanDuty, SetFanMode, SetFanProfile, WriteBuffer,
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
        for<'w> WriteBuffer<&'w mut RequestBuffer>: Extend<&'w R::RequestData>,
        R::ResponseData: for<'i> TryFrom<&'i [u8], Error = proto::Error>,
    {
        let req_buf = RequestBuffer::format::<R>(data);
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
        self.make_request::<GetThermistorTemperature>(&sensor)
            .await
            .map(|value| value.temperature)
    }

    /// Get all thermistors temperatures
    pub async fn thermistor_temperatures(&mut self) -> Result<Map<Thermistor, CentiCelsius>> {
        let pres = self.thermistors_presence().await?;
        let mut values = Map::default();
        for sensor in 0..4 {
            let sensor = sensor.try_into()?;
            if pres.is_connected(&sensor) {
                let value = self.thermistor_temperature(&sensor).await?;
                values.insert(sensor, value);
            }
        }
        Ok(values)
    }

    /// Get voltage readings
    pub async fn rail_voltage(&mut self, rail: &VoltageRail) -> Result<CentiVolts> {
        self.make_request::<GetRailVoltage>(rail)
            .await
            .map(|value| value.voltage)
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
        self.make_request::<GetFanRpm>(fan)
            .await
            .map(|value| value.rpm)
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

    /*
    /// Get all LED colors
    pub async fn get_led_colors(&mut self) -> Result<Vec<Color>> {
        self.make_request::<GetLedColors>(&NoData).await
    }

    /// Set LED color for a specific LED
    pub async fn set_led_color(&mut self, led: u8, color: &Color) -> Result<()> {
        self.make_request::<SetLedColor>(&(led, color)).await
    }

    /// Set temperature setpoint for a specific thermistor
    pub async fn set_setpoint(&mut self, thermistor: u8, temp: i16) -> Result<()> {
        use proto::SetSetpoint;
        self.make_request::<SetSetpoint>(&(thermistor, temp)).await
    }

    /// Get LED effect
    pub async fn get_led_effect(&mut self) -> Result<proto::LedEffect> {
        use proto::GetLedEffect;
        self.make_request::<GetLedEffect>(&NoData).await
    }

    /// Set LED effect
    pub async fn set_led_effect(&mut self, effect: &proto::LedEffect) -> Result<()> {
        use proto::SetLedEffect;
        self.make_request::<SetLedEffect>(&effect).await
    }

    /// Get all fan profiles
    pub async fn get_fan_profiles(&mut self) -> Result<Vec<proto::FanProfile>> {
        self.make_request::<GetFanProfiles>(&NoData).await
    }

    /// Set fan profile
    pub async fn set_fan_profile(&mut self, profile: &FanProfile) -> Result<()> {
        self.make_request::<SetFanProfile>(&profile).await;
        Ok(())
    }
    */
}
