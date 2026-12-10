//! 1:1 port of `packages/app/src/shell/notifications/sound.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SoundOption {
    pub id: &'static str,
    pub label: &'static str,
}

pub type SoundID = &'static str;

pub const SOUND_OPTIONS: &[SoundOption] = &[
    SoundOption { id: "alert-01", label: "sound.option.alert01" },
    SoundOption { id: "alert-02", label: "sound.option.alert02" },
    SoundOption { id: "alert-03", label: "sound.option.alert03" },
    SoundOption { id: "alert-04", label: "sound.option.alert04" },
    SoundOption { id: "alert-05", label: "sound.option.alert05" },
    SoundOption { id: "alert-06", label: "sound.option.alert06" },
    SoundOption { id: "alert-07", label: "sound.option.alert07" },
    SoundOption { id: "alert-08", label: "sound.option.alert08" },
    SoundOption { id: "alert-09", label: "sound.option.alert09" },
    SoundOption { id: "alert-10", label: "sound.option.alert10" },
    SoundOption { id: "bip-bop-01", label: "sound.option.bipbop01" },
    SoundOption { id: "bip-bop-02", label: "sound.option.bipbop02" },
    SoundOption { id: "bip-bop-03", label: "sound.option.bipbop03" },
    SoundOption { id: "bip-bop-04", label: "sound.option.bipbop04" },
    SoundOption { id: "bip-bop-05", label: "sound.option.bipbop05" },
    SoundOption { id: "bip-bop-06", label: "sound.option.bipbop06" },
    SoundOption { id: "bip-bop-07", label: "sound.option.bipbop07" },
    SoundOption { id: "bip-bop-08", label: "sound.option.bipbop08" },
    SoundOption { id: "bip-bop-09", label: "sound.option.bipbop09" },
    SoundOption { id: "bip-bop-10", label: "sound.option.bipbop10" },
    SoundOption { id: "staplebops-01", label: "sound.option.staplebops01" },
    SoundOption { id: "staplebops-02", label: "sound.option.staplebops02" },
    SoundOption { id: "staplebops-03", label: "sound.option.staplebops03" },
    SoundOption { id: "staplebops-04", label: "sound.option.staplebops04" },
    SoundOption { id: "staplebops-05", label: "sound.option.staplebops05" },
    SoundOption { id: "staplebops-06", label: "sound.option.staplebops06" },
    SoundOption { id: "staplebops-07", label: "sound.option.staplebops07" },
    SoundOption { id: "nope-01", label: "sound.option.nope01" },
    SoundOption { id: "nope-02", label: "sound.option.nope02" },
    SoundOption { id: "nope-03", label: "sound.option.nope03" },
    SoundOption { id: "nope-04", label: "sound.option.nope04" },
    SoundOption { id: "nope-05", label: "sound.option.nope05" },
    SoundOption { id: "nope-06", label: "sound.option.nope06" },
    SoundOption { id: "nope-07", label: "sound.option.nope07" },
    SoundOption { id: "nope-08", label: "sound.option.nope08" },
    SoundOption { id: "nope-09", label: "sound.option.nope09" },
    SoundOption { id: "nope-10", label: "sound.option.nope10" },
    SoundOption { id: "nope-11", label: "sound.option.nope11" },
    SoundOption { id: "nope-12", label: "sound.option.nope12" },
    SoundOption { id: "yup-01", label: "sound.option.yup01" },
    SoundOption { id: "yup-02", label: "sound.option.yup02" },
    SoundOption { id: "yup-03", label: "sound.option.yup03" },
    SoundOption { id: "yup-04", label: "sound.option.yup04" },
    SoundOption { id: "yup-05", label: "sound.option.yup05" },
    SoundOption { id: "yup-06", label: "sound.option.yup06" },
];

pub fn sound_src(id: Option<&str>) -> Option<String> {
    let id = id?;
    SOUND_OPTIONS
        .iter()
        .find(|option| option.id == id)
        .map(|option| format!("assets/audio/{}.aac", option.id))
}

pub fn play_sound(_src: Option<&str>) -> Option<Box<dyn FnOnce() + Send>> {
    None
}

pub fn play_sound_by_id(id: Option<&str>) -> Option<Box<dyn FnOnce() + Send>> {
    let src = sound_src(id)?;
    play_sound(Some(&src))
}
