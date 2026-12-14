# GestureLegend

What the pointer gestures of a view do, where no label on the view itself can say it.

**Anatomy.** Per gesture one text in `label` style, `text-4`, capitals: the gesture, `·`, what it does (`DRAG HIT ↕ · VELOCITY`). `space-4` between gestures. As many to a line as fit, `space-1` between lines; a gesture never breaks across two.

**States.** One: it is not interactive.

**Use.** Under the velocity lane of the [Grid](Grid.md) (`design/screens/m2/play-view.png`), and left out where the window is too low for it over the Song strip. For keys, use a [KeyLegend](KeyLegend.md).

**egui.** `GestureLegend::new(&[("CLICK ROW", "SELECT PAD"), …])`; each gesture is an AccessKit `Label`.
