use crate::browser::Browser;
use std::time::Duration;
use x11rb::{
    connection::Connection,
    protocol::{Event, xproto::*},
    wrapper::ConnectionExt as _,
};
x11rb::atom_manager! {
    Atoms:AtomsCookie{WM_PROTOCOLS,WM_DELETE_WINDOW,_NET_WM_NAME,UTF8_STRING,CLIPBOARD,PASTE,}
}

pub fn run(mut app: Browser, width: u32, height: u32) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, idx) = x11rb::connect(None)?;
    let setup = conn.setup();
    let screen = &setup.roots[idx];
    let mut w = (width as u16).min(screen.width_in_pixels);
    let mut h = (height as u16).min(screen.height_in_pixels);
    let win = conn.generate_id()?;
    let gc = conn.generate_id()?;
    let atoms = Atoms::new(&conn)?.reply()?;
    let mask = EventMask::EXPOSURE
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::KEY_PRESS
        | EventMask::BUTTON_PRESS;
    conn.create_window(
        screen.root_depth,
        win,
        screen.root,
        0,
        0,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .event_mask(mask)
            .background_pixel(screen.white_pixel),
    )?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    conn.change_property32(
        PropMode::REPLACE,
        win,
        atoms.WM_PROTOCOLS,
        AtomEnum::ATOM,
        &[atoms.WM_DELETE_WINDOW],
    )?;
    conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"chromium-rust\0Chromium-rust\0",
    )?;
    conn.map_window(win)?;
    let keys = conn
        .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)?
        .reply()?;
    let stride = usize::from(keys.keysyms_per_keycode);
    conn.flush()?;
    while !app.quit {
        app.poll();
        while let Some(event) = conn.poll_for_event()? {
            match event {
                Event::ClientMessage(e) if e.data.as_data32()[0] == atoms.WM_DELETE_WINDOW => {
                    app.quit = true
                }
                Event::DestroyNotify(_) => app.quit = true,
                Event::ConfigureNotify(e) => {
                    w = e.width.clamp(1, 4096);
                    h = e.height.clamp(1, 4096);
                    app.dirty = true;
                }
                Event::Expose(_) => app.dirty = true,
                Event::ButtonPress(e) => match e.detail {
                    1 | 2 => app.click(e.event_x.into(), e.event_y.into(), e.detail == 2),
                    4 => app.scroll(92.),
                    5 => app.scroll(-92.),
                    8 => app.action("back"),
                    9 => app.action("forward"),
                    _ => {}
                },
                Event::KeyPress(e) => {
                    let ctrl = e.state.contains(KeyButMask::CONTROL);
                    let alt = e.state.contains(KeyButMask::MOD1);
                    let shift = e.state.contains(KeyButMask::SHIFT);
                    let index = usize::from(e.detail.saturating_sub(setup.min_keycode)) * stride;
                    let plain = keys.keysyms.get(index).copied().unwrap_or(0);
                    let symbol = if shift && stride > 1 {
                        keys.keysyms
                            .get(index + 1)
                            .copied()
                            .filter(|v| *v != 0)
                            .unwrap_or(plain)
                    } else {
                        plain
                    };
                    let key = xkeysym::Keysym::new(symbol);
                    if ctrl && key == xkeysym::Keysym::v {
                        conn.convert_selection(
                            win,
                            atoms.CLIPBOARD,
                            atoms.UTF8_STRING,
                            atoms.PASTE,
                            e.time,
                        )?;
                        conn.flush()?;
                    } else {
                        app.key(key, ctrl, shift, alt);
                    }
                }
                Event::SelectionNotify(e) if e.property == atoms.PASTE => {
                    let text = conn
                        .get_property(true, win, atoms.PASTE, atoms.UTF8_STRING, 0, 4096)?
                        .reply()?;
                    app.input(&String::from_utf8_lossy(&text.value));
                }
                _ => {}
            }
            if app.quit {
                break;
            }
        }
        if !app.quit && app.dirty {
            let title = app.title();
            conn.change_property8(
                PropMode::REPLACE,
                win,
                atoms._NET_WM_NAME,
                atoms.UTF8_STRING,
                title.as_bytes(),
            )?;
            conn.change_property8(
                PropMode::REPLACE,
                win,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                title.as_bytes(),
            )?;
            let mut pixels = app.draw(w.into(), h.into());
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
            let row = usize::from(w) * 4;
            let rows = ((usize::from(setup.maximum_request_length) * 4 - 64) / row).max(1);
            for (i, chunk) in pixels[..row * usize::from(h)]
                .chunks(row * rows)
                .enumerate()
            {
                conn.put_image(
                    ImageFormat::Z_PIXMAP,
                    win,
                    gc,
                    w,
                    (chunk.len() / row) as u16,
                    0,
                    (i * rows) as i16,
                    0,
                    screen.root_depth,
                    chunk,
                )?;
            }
            conn.flush()?;
        }
        let poll = Duration::from_millis(12);
        std::thread::sleep(app.next_script_delay().unwrap_or(poll).min(poll));
    }
    app.save()?;
    Ok(())
}
