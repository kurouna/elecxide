/**
 * `cargo run -p app --example demo` が書き出したものに、字幕と打ったキーを付けて動画にする。
 * 元: elecxzy `test/e2e/demo/recorder/main.cjs`
 *
 *   electron scripts/demo/encode.cjs <書き出したフォルダ> <出力.mp4> [確かめる絵を残す秒,秒,…]
 *
 * 見えないウィンドウの canvas に、撮ったときと同じ速さで描き、MediaRecorder で録る。同じ長さだけ掛かる。
 * 秒を渡すと、動画にはせず、その時々の絵を 1 枚に並べて `<出力>.png` に書く。
 */
'use strict';
const path = require('node:path');
const { app, BrowserWindow, ipcMain } = require('electron');

const [folder, out, stills] = process.argv.slice(2).filter((arg) => !arg.startsWith('--'));
// 見えないウィンドウでも、描く間を空けない
app.commandLine.appendSwitch('disable-renderer-backgrounding');
app.commandLine.appendSwitch('disable-background-timer-throttling');
app.commandLine.appendSwitch('disable-backgrounding-occluded-windows');

app.whenReady().then(async () => {
    if (!folder || !out) {
        console.log('ERROR encode.cjs <フォルダ> <出力.mp4>');
        return app.exit(2);
    }
    const win = new BrowserWindow({
        show: false,
        webPreferences: { nodeIntegration: true, contextIsolation: false, backgroundThrottling: false },
    });
    ipcMain.on('said', (_e, line) => console.log(line));
    ipcMain.once('done', (_e, code) => app.exit(code));
    await win.loadFile(path.join(__dirname, 'encode.html'));
    win.webContents.send('start', {
        folder: path.resolve(folder),
        out: path.resolve(out),
        stills: stills ? stills.split(',').map(Number) : null,
    });
});
