// macOS に付いている日本語 IME を使えるようにして、選ぶ。CI の使い捨ての計算機で、`scripts/check-ime.py` が呼ぶ。

import Carbon
import Foundation

let input = "com.apple.inputmethod.Kotoeri.RomajiTyping"
let japanese = input + ".Japanese"

func source(_ id: String) -> TISInputSource? {
    let wanted = [kTISPropertyInputSourceID as String: id] as CFDictionary
    let found = TISCreateInputSourceList(wanted, true)?.takeRetainedValue() as? [TISInputSource]
    return found?.first
}

// 親を使えるようにしてから、その中の「ひらがな」を使えるようにする
for id in [input, japanese] {
    guard let found = source(id) else { fatalError("\(id) が無い") }
    print(id, "enable:", TISEnableInputSource(found))
}
// 使えるようになるまで、少しかかる
for _ in 0..<50 {
    if let found = source(japanese) { TISSelectInputSource(found) }
    RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2))
    let now = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
    if let id = TISGetInputSourceProperty(now, kTISPropertyInputSourceID),
        Unmanaged<CFString>.fromOpaque(id).takeUnretainedValue() as String == japanese
    {
        print("selected:", japanese)
        exit(0)
    }
}
fatalError("\(japanese) を選べない")
