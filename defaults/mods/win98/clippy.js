// The Office Assistant, floating over the desktop. When an agent needs you
// (blocked) or finished while you looked away (done), it pops a balloon that
// takes you there. Click it for a tip. Display Properties (or its balloon)
// hides it; Start > Programs > Accessories brings it back.

import { div, image } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { agents, run, shared, setShared, placement } from "herdr";
import { C, ASSETS, unit, root, button, label, sfx, own } from "./kit.js";

const TIPS = [
  "エージェントを束ねているようですね。\n\n知っていましたか？ Ctrl+Esc で [スタート] メニューが開きます。",
  "表示中のタブのタスクバーボタンをクリックすると\n最小化（退避）されます。\nもう一度クリックすると元に戻ります。",
  "Ctrl+Shift+Esc で [プログラムの強制終了] を開きます。\n実行中の全ターミナルの確認とタスクの終了ができます。",
  "デスクトップ上のフォルダを右クリックすると、\nそのスペースの名前変更や削除ができます。",
  "エージェントの作業待ちですか？ デスクトップに\nマインスイーパがありますよ。誰にも言いませんから。",
  "ウィンドウのタイトルバーをダブルクリックすると\n最大化します。もう一度ダブルクリックすると元に戻ります。",
  "[スタート] > [ファイル名を指定して実行] で、\n1998年風に任意のコマンドを新しいウィンドウで開けます。",
  "[Windows の終了] > [MS-DOS モードで再起動] を選ぶと、\nターミナルレイアウトに切り替わります。",
  "[ログオフ] を選ぶと Herdr の標準レイアウトに戻ります。\n寂しくなりますね。",
];

export default class Clippy {
  init() {
    this.dismissed = new Set();
    this.tip = null;
  }

  news() {
    const list = agents()
      .filter((a) => (a.status === "blocked" || a.status === "done") && !a.focused)
      .filter((a) => !this.dismissed.has(`${a.address}:${a.status}`))
      .sort((a, b) => (a.status === "blocked") - (b.status === "blocked") || a.seq - b.seq);
    return list.pop() ?? null;
  }

  render(_cx) {
    if (shared("win98.clippy") === "off") return div();
    const u = unit();
    const a = this.news();
    const right = placement()?.edge !== "left";
    let balloon = null;
    if (a) {
      const name = a.program?.name ?? a.app ?? "エージェント";
      const where = `'${a.space_name} \\ ${a.tab_name}'`;
      const text =
        a.status === "blocked"
          ? `${where} の ${name} が\nあなたの応答を待っているようです。\n\n確認しますか？`
          : `${where} の ${name} の\n作業が完了したようです。\n\n結果を確認しますか？`;
      balloon = this.balloon(u, text, [
        ["表示する", () => {
          run("agent.focus", { terminal: a.address });
          this.dismissed.add(`${a.address}:${a.status}`);
        }],
        ["後で", () => this.dismissed.add(`${a.address}:${a.status}`)],
      ]);
    } else if (this.tip !== null) {
      balloon = this.balloon(u, TIPS[this.tip % TIPS.length], [
        ["次のヒント", () => (this.tip = (this.tip + 1) % TIPS.length)],
        ["閉じる", () => (this.tip = null)],
        ["アシスタントを隠す", () => setShared("win98.clippy", "off")],
      ]);
    }
    // Clean the dismissed list once their agents moved on.
    for (const k of [...this.dismissed]) {
      const [addr, st] = k.split(":");
      if (!agents().some((x) => x.address === addr && x.status === st)) this.dismissed.delete(k);
    }
    const clip = own(
      div()
        .id("clippy")
        .relative()
        .flex_none()
        .cursor_pointer()
        .when(Boolean(a), (el) => el.loop("top", { from: 0, to: u(-5), period: 800 }))
        .on_click((_e, cx) => {
          this.tip = this.tip === null ? Math.floor(Math.random() * TIPS.length) : null;
          sfx("clippy");
          cx.notify();
        })
        .child(image(`${ASSETS}/img/clippy.svg`).w(u(64)).h(u(80))),
    );
    return root(
      u,
      v_flex()
        .p(u(4))
        .gap(u(2))
        .map((el) => (right ? el.items_end() : el.items_start())),
    )
      .when(Boolean(balloon), (el) => el.child(balloon))
      .child(clip);
  }

  balloon(u, text, actions) {
    return v_flex()
      .w(u(200))
      .p(u(8))
      .gap(u(8))
      .bg(C.tip)
      .border(u(1))
      .border_color(C.text)
      .rounded(u(8))
      .child(
        v_flex().children(
          String(text)
            .split("\n")
            .map((l) => div().child(l || " ")),
        ),
      )
      .child(
        v_flex()
          .gap(u(3))
          .children(
            actions.map(([t, fn], i) =>
              own(
                h_flex()
                  .id(`clip-${i}`)
                  .gap(u(5))
                  .items_center()
                  .cursor_pointer()
                  .on_click((_e, cx) => {
                    fn();
                    cx.notify();
                  })
                  .child(div().w(u(7)).h(u(7)).rounded(u(4)).bg(C.navy))
                  .child(div().text_color(C.navy).underline().child(t)),
              ),
            ),
          ),
      );
  }
}
