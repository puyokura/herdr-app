// The desktop's icons, down the left edge of the teal: My Computer, the
// Recycle Bin, every space as a folder (the shown one selected, its agents'
// state as a badge), the games, Network Neighborhood. One click opens (Win98's
// "single-click to open" web style); right-click for each icon's menu, or the
// desktop's.

import { div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { spaces, run } from "herdr";
import { C, unit, root, icon, openMenu, openDialog, perform, sfx } from "./kit.js";
import { closeSpaceAsk } from "./taskbar.js";

export default class Desktop {
  init() {
    this.sel = null;
  }

  item(u, key, ico, text, o = {}) {
    const on = o.selected ?? this.sel === key;
    const badge = o.badge;
    return v_flex()
      .id(`dk-${key}`)
      .flex_none()
      .w(u(76))
      .pt(u(4))
      .pb(u(6))
      .items_center()
      .gap(u(3))
      .on_mouse_down("left", (_e, cx) => {
        cx.stop_propagation();
        this.sel = key;
        cx.notify();
      })
      .on_click((_e, cx) => {
        o.open?.();
        cx.notify();
      })
      .on_mouse_down("right", (_e, cx) => {
        cx.stop_propagation();
        this.sel = key;
        if (o.menu) openMenu(o.menu());
        cx.notify();
      })
      .child(
        div()
          .relative()
          .child(icon(u, ico, 32))
          .when(on, (el) => el.child(div().absolute().top(0).left(0).size_full().bg("#00008060")))
          .when(Boolean(badge), (el) =>
            el.child(
              div()
                .absolute()
                .left(u(-2))
                .bottom(u(-2))
                .child(icon(u, badge, 16))
                .when(badge === "warn-badge", (b) => b.loop("opacity", { from: 0, to: 1, period: 900 })),
            ),
          ),
      )
      .child(
        div()
          .max_w(u(74))
          .px(u(1))
          .text_center()
          .text_color(C.white)
          .border(u(1))
          .border_color(on ? "#ffff00" : "#00000000")
          .when(on, (el) => el.bg(C.navy))
          .child(text),
      );
  }

  render(_cx) {
    const u = unit();
    const all = spaces();
    const badgeOf = (s) => (s.status === "blocked" ? "warn-badge" : s.status === "working" ? "hourglass" : s.status === "done" ? "check-badge" : null);
    const items = [
      this.item(u, "computer", "computer", "マイ コンピュータ", { open: () => openDialog("mycomputer", {}) }),
      this.item(u, "bin", "bin", "ごみ箱", { open: () => openDialog("bin", {}) }),
      ...all.map((s) =>
        this.item(u, s.id, s.machine ? "netfolder" : s.active ? "folder-open" : "folder", s.name, {
          selected: s.active,
          badge: badgeOf(s),
          open: () => run("space.select", { id: s.id }),
          menu: () => [
            { label: "開く(&O)", bold: true, act: { run: ["space.select", { id: s.id }] } },
            { label: "新しいタブ(&T)...", act: { dialog: { kind: "prompt", title: "新しいタブ", text: `'${s.name}' の新しいタブの名前を入力してください:`, icon: "dos", command: { name: "tab.new", args: { space: s.id } } } } },
            { sep: true },
            { label: "名前の変更(&N)", act: { dialog: { kind: "prompt", title: "名前の変更", text: "このスペースの新しい名前を入力してください:", icon: "folder", value: s.name, command: { name: "space.rename", args: { id: s.id } } } } },
            { label: "削除(&D)", act: { dialog: { kind: "confirm", ...closeSpaceAsk(s) } } },
            { sep: true },
            {
              label: "プロパティ(&R)",
              act: {
                dialog: {
                  kind: "message",
                  title: `${s.name} のプロパティ`,
                  icon: "folder",
                  text: `種類:  スペース\n場所:  ${s.machine ?? "このコンピュータ"}\nフォルダ:  ${s.folder || "~"}\nブランチ:  ${s.branch ?? "(なし)"}\n内容:  ${s.tabs.length} 個のタブ\n状態:  ${s.status ?? "待機中"}`,
                },
              },
            },
          ],
        }),
      ),
      this.item(u, "mines", "mines", "マインスイーパ", { open: () => perform({ app: "mines" }) }),
      this.item(u, "sol", "sol", "ソリティア", { open: () => perform({ app: "sol" }) }),
      this.item(u, "net", "network", "ネットワーク コンピュータ", { open: () => openDialog("network", {}) }),
    ];
    return root(
      u,
      v_flex()
        .id("desktop")
        .size_full()
        .pt(u(6))
        .items_center()
        .overflow_y_scroll()
        .on_mouse_down("left", (_e, cx) => {
          this.sel = null;
          cx.notify();
        })
        .on_mouse_down("right", () => {
          sfx("menu");
          openMenu([
            { label: "アイコンの整列(&I)", sub: [{ label: "名前順(&N)", disabled: true }, { label: "種類順(&T)", disabled: true }, { label: "自動整列(&A)", checked: true, disabled: true }] },
            { label: "等間隔に整列(&U)", disabled: true },
            { sep: true },
            { label: "最新の情報に更新(&R)", act: { run: ["layout.switch", { name: "win98" }] } },
            { sep: true },
            { label: "貼り付け(&P)", disabled: true },
            { label: "ショートカットの貼り付け(&S)", disabled: true },
            { sep: true },
            {
              label: "新規作成(&W)",
              sub: [
                { label: "スペース(&S)...", icon: "folder", act: { dialog: { kind: "prompt", title: "新しいスペース", text: "新しいスペースの名前を入力してください:", icon: "folder", machines: true, command: { name: "space.new", args: {} } } } },
                { label: "タブ(&T)...", icon: "dos", act: { dialog: { kind: "prompt", title: "新しいタブ", text: "新しいタブの名前を入力してください:", icon: "dos", command: { name: "tab.new", args: {} } } } },
              ],
            },
            { sep: true },
            { label: "プロパティ(&R)", act: { dialog: { kind: "display" } } },
          ]);
        }),
    ).children(items);
  }
}
