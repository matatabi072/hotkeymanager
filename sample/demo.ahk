; HotkeyManager インポート動作確認用サンプルスクリプト (AutoHotkey v1/v2 風の混在)

; メモ帳を開く
#n::Run notepad.exe

; 電卓を開く
#c::Run calc.exe

^!d::SendText "2026-07-07"  ; 日付を入力

; 音量を上げる
F13::
{
    Send "{Volume_Up}"
}

XButton2::Send "{Browser_Back}"

; 以下は解析対象外（ホットストリング・2キー組み合わせ）
::btw::by the way
Numpad0 & Numpad1::MsgBox
