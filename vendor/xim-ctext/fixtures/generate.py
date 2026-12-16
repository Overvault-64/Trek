#!/usr/bin/env python3
"""What the real libX11 makes of text as COMPOUND_TEXT, for the tests (src/tests.rs).

    xvfb-run python3 generate.py > libx11.txt     the fixtures
    xvfb-run python3 generate.py --all DIR        every character by itself, a file a locale

Run on Linux with libX11 and the locales below (Debian's `locales` package). libX11 picks the
character sets by locale, so each text is written in all of them, and the same octets once. The
second form is for src/tests.rs's `every_character_libx11_writes`, which reads DIR from
TREK_LIBX11_CHARACTERS (35 MB, so not in the repository).
"""
import ctypes
import ctypes.util
import locale
import os
import sys

LOCALES = ['en_US', 'zh_CN', 'zh_TW', 'zh_HK', 'ko_KR', 'ja_JP', 'th_TH']
TEXTS = [
    # Chinese
    '你', '你好', '中文输入法', '很高兴认识你，朋友！', '今天是2026年12月16日', '——', '·', '价格：¥100，€5',
    '繁體中文輸入', '香港嘅嘢', '㐀𠮷',
    # Korean: 똠 and 뷁 aren't in KS C 5601
    '한', '안녕하세요', '넌 최고야!', '똠방각하', '뷁',
    # Japanese
    '東京', '知ってるつもり(B', '10〜20−5‖¬¢£', 'ﾊﾝｶｸ', '‾', '丂',
    # One octet a character: a dead key's, Compose's, and the other alphabets
    'é', '¿Qué tal?', 'Ã©', 'Łódź', 'ğüşİ', 'Ħ', 'Ēā', 'œ', 'ŵ', 'Ελλάδα', 'Привет, мир', 'שלום',
    'مرحبا', 'ภาษาไทย', 'Tiếng Việt', '“quotes”',
    # Beyond the sets, several at once, and what isn't a letter
    '👍🏽 ok', '日本語と한국어 and 中文 é', '☃', 'plain ASCII ~\\', 'a\tb\nc',
]


class XTextProperty(ctypes.Structure):
    _fields_ = [('value', ctypes.POINTER(ctypes.c_ubyte)), ('encoding', ctypes.c_ulong),
                ('format', ctypes.c_int), ('nitems', ctypes.c_ulong)]


def encoder():
    x11 = ctypes.CDLL(ctypes.util.find_library('X11'))
    x11.XOpenDisplay.restype = ctypes.c_void_p
    display = ctypes.c_void_p(x11.XOpenDisplay(None))
    if not display:
        sys.exit('no X display: run this under xvfb-run')
    convert = x11.Xutf8TextListToTextProperty
    convert.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_char_p), ctypes.c_int, ctypes.c_int,
                        ctypes.POINTER(XTextProperty)]

    def encode(text):
        """The octets, or None for a text libX11 couldn't write in full."""
        prop = XTextProperty()
        one = (ctypes.c_char_p * 1)(text.encode())
        status = convert(display, one, 1, 1, ctypes.byref(prop))  # 1: XCompoundTextStyle
        return bytes(prop.value[:prop.nitems]) if status == 0 else None
    return encode


def in_locale(name, work):
    """libX11 keeps the first locale it's used with, so each has a process of its own."""
    if os.fork() == 0:
        locale.setlocale(locale.LC_ALL, name + '.UTF-8')
        work(encoder())
        sys.stdout.flush()
        os._exit(0)
    if os.wait()[1]:
        sys.exit(f'{name}: failed')


def main():
    if sys.argv[1:2] == ['--all']:
        for name in LOCALES:
            def every(encode, name=name):
                with open(os.path.join(sys.argv[2], name), 'w') as out:
                    for code in [*range(0x20, 0x7F), *range(0xA0, 0xD800), *range(0xE000, 0x30000)]:
                        octets = encode(chr(code))
                        if octets is not None:
                            out.write(f'{code:x} {octets.hex()}\n')
            in_locale(name, every)
        return
    print('# Made by generate.py: the locale, the octets libX11 wrote, the text (\\t, \\n and \\\\ escaped).', flush=True)
    for text in TEXTS:
        seen = set()
        for name in LOCALES:
            read, write = os.pipe()
            in_locale(name, lambda encode: os.write(write, encode(text) or b''))
            os.close(write)
            octets = os.read(read, 65536)
            os.close(read)
            if octets and octets not in seen:
                seen.add(octets)
                escaped = text.replace('\\', '\\\\').replace('\t', '\\t').replace('\n', '\\n')
                print(name, octets.hex(), escaped, flush=True)


main()
