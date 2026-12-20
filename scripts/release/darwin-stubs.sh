#!/bin/sh
# Writes the .tbd stubs a macOS link away from a Mac needs, into a directory:
#
#   scripts/release/darwin-stubs.sh <dir>
#
# zig has macOS's libSystem and no other of its libraries. A stub says which
# symbols a library has, so that the link resolves; the library itself is the
# Mac's own. A symbol added to what plx-shot uses is an undefined symbol at
# the link, and goes here.
set -eu
dir=$1

stub() { # file, install name, current version, symbols
  mkdir -p "$(dirname "$dir/$1")"
  cat > "$dir/$1" <<TBD
--- !tapi-tbd
tbd-version:     4
targets:         [ arm64-macos ]
install-name:    '$2'
current-version: $3
exports:
  - targets:         [ arm64-macos ]
    symbols:         [ $(echo $4 | sed 's/ /, /g') ]
...
TBD
}
framework() { # name, version, symbols
  stub "$1.framework/$1.tbd" "/System/Library/Frameworks/$1.framework/Versions/$2/$1" 1 "$3"
}

stub libobjc.tbd /usr/lib/libobjc.A.dylib 228 '_class_addIvar _class_addMethod _class_copyIvarList
  _class_copyMethodList _class_copyProtocolList
  _class_getInstanceVariable _class_getName _class_isMetaClass
  _class_respondsToSelector _ivar_getName _ivar_getOffset
  _ivar_getTypeEncoding _method_copyArgumentType _method_copyReturnType
  _method_getImplementation _method_getName _method_getTypeEncoding
  _method_setImplementation _objc_alloc _objc_autoreleasePoolPop
  _objc_autoreleasePoolPush _objc_copyClassList _objc_copyProtocolList
  _objc_getClass _objc_getProtocol _objc_msgSend _objc_registerProtocol
  _objc_release _objc_retain _objc_retainAutoreleasedReturnValue
  _object_getClass _protocol_addMethodDescription _protocol_addProtocol
  _protocol_copyProtocolList _protocol_getName _sel_getName
  _sel_registerName'
framework Foundation C '_NSSearchPathForDirectoriesInDomains'
framework CoreFoundation A '_CFArrayGetCount _CFArrayGetValueAtIndex _CFBooleanGetValue
  _CFCopyDescription _CFDictionaryCreate _CFGetRetainCount _CFGetTypeID
  _CFRelease _CFRetain _CFStringCreateWithBytes _CFStringGetBytes
  _CFStringGetCStringPtr _CFStringGetLength _CFURLCopyFileSystemPath
  _CFURLGetString _CFURLGetTypeID _kCFBooleanFalse _kCFBooleanTrue'
framework CoreText A '_CTFontCollectionCreateFromAvailableFonts
  _CTFontCollectionCreateMatchingFontDescriptors _CTFontCopyFamilyName
  _CTFontCreateForString _CTFontCreateForStringWithLanguage
  _CTFontCreateWithFontDescriptor _CTFontDescriptorCopyAttribute
  _CTFontDescriptorCreateWithAttributes _kCTFontURLAttribute'
