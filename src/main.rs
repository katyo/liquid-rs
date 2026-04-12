use liquid_rs::{Handle, Result};
//use simple_logger::SimpleLogger;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    simple_logger::init_with_env().unwrap();

    let mut handle = Handle::open().await?;

    let fw_ver = handle.firmware_version().await?;
    let bl_ver = handle.bootloader_version().await?;
    let t_pres = handle.thermistors_presence().await?;
    let t_vals = handle.thermistor_temperatures().await?;
    let r_volts = handle.rail_voltages().await?;
    let f_rpms = handle.fan_rpms().await?;

    println!("Fw: {fw_ver} Bl: {bl_ver} T: {t_pres:?} {t_vals:?} V: {r_volts:?} R: {f_rpms:?}");

    /*
    writer.write_output_report(&[0x0, 0xb0]).await?;
    let mut buffer = [0u8; 8];
    let size = reader.read_input_report(&mut buffer).await?;
    println!("{:?}", &buffer[..size]);
    */
    Ok(())
}
