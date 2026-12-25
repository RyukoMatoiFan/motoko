//! The CLI and standalone plugins use the same filter builders.
macro_rules! restoration {
    ($($name:ident),*) => {
        $(mod $name {include!(concat!("../plugins/common/",stringify!($name),".rs"));})*
        pub const NAMES:&[&str]=&[$(stringify!($name)),*];
        pub fn filter(name:&str, params:&str, video:bool)->anyhow::Result<String>{
            match name {
                $(stringify!($name)=>$name::filter(params,video),)*
                _=>anyhow::bail!("Unknown restoration filter {name}")
            }
        }
    }
}
restoration!(
    rev_color,
    rev_deband,
    rev_deblock,
    rev_deblur,
    rev_denoise,
    rev_interpolate,
    rev_stabilize,
    rev_upscale
);
