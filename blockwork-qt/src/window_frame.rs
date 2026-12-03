use cxx_qt_lib::QRect;

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("window_frame.h");

        fn blockwork_set_window_frame_margin(margin: i32);
        type QRect = cxx_qt_lib::QRect;
        fn blockwork_set_window_input_region(frame: &QRect);
    }
}

pub fn set_input_region(frame: &QRect) {
    ffi::blockwork_set_window_input_region(frame);
}

pub fn set_margin(margin: i32) {
    ffi::blockwork_set_window_frame_margin(margin);
}
