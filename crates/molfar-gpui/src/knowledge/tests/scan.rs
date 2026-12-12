use super::*;

#[gpui::test]
fn a_save_during_a_scan_does_not_start_another_until_the_first_finishes(cx: &mut TestAppContext) {
    let vault = fixture(&[("beta.md", "Beta body\n")]);
    let window = open(cx, vault.data.clone());
    let release = window
        .update(cx, |view, _, cx| {
            view.service.update(cx, |service, _| service.hold_scans())
        })
        .unwrap();
    let baseline = window
        .update(cx, |view, _, cx| {
            let baseline = view.service.read(cx).scans_entered();
            view.reload(cx);
            baseline
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.service.read(cx).scans_entered(), baseline + 1);
            view.source
                .update(cx, |input, cx| input.set_text("Edited body\n".into(), cx));
            view.save(cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.service.read(cx).scans_entered(), baseline + 1);
        })
        .unwrap();
    release.try_send(()).unwrap();
    cx.run_until_parked();
    window
        .update(cx, |view, _, cx| {
            assert_eq!(view.service.read(cx).scans_entered(), baseline + 2);
        })
        .unwrap();
    release.try_send(()).ok();
    cx.run_until_parked();
}
