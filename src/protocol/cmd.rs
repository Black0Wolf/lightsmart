//! `AppConstant.ElkCMD` – the command bytes understood by the controller.

/// Command byte placed at offset 2 of every E1 frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ElKCmd {
    Brightness = 1,
    Speed = 2,
    Mode = 3,
    OnOff = 4,
    Color = 5,
    Mic = 6,
    MicOnOff = 7,
    PhoneMainRhythm = 8,
    Custom = 10,
    SetSerialPortBaudRate = 11,
    Timer = 13,
    HumanSensor = 18,
    Bind = 19,
    SetGroup = 20,
    SpiledParam = 33,
    SymphonyCollapseMode = 34,
    SetCopperWireMode = 35,
    SetScene = 49,
    StartSetSceneDiy = 50,
    SetSceneDiyColor = 51,
    EndSetSceneDiy = 52,
    GetSceneDiy = 54,
    GetSetSceneDiyForLightStrip = 55,
    StopPlay = 128,
    Seq = 129,
    TimerSwitch = 130,
    DataTime = 131,
    Info = 132,
    PairedHost = 136,
    MultiTimerSetting = 137,
    MultiTimerRead = 138,
    LockHost = 140,
    SetAppType = 234,
    DiyFunction = 253,
    ColorfulSyncLampPenetrate = 255,
}

impl ElKCmd {
    pub fn value(self) -> u8 {
        self as u8
    }
}

impl std::fmt::Display for ElKCmd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}(0x{:02X})", self, self.value())
    }
}
