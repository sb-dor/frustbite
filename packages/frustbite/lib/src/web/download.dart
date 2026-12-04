import 'dart:async';
import 'dart:js_interop';
import 'dart:typed_data';

// The few browser APIs a download needs, declared here so the package does
// not depend on package:web.

@JS('Blob')
extension type _Blob._(JSObject _) implements JSObject {
  external factory _Blob(JSArray<JSAny> parts, _BlobOptions options);
}

extension type _BlobOptions._(JSObject _) implements JSObject {
  external factory _BlobOptions({String type});
}

@JS('URL.createObjectURL')
external String _createObjectUrl(_Blob blob);

@JS('URL.revokeObjectURL')
external void _revokeObjectUrl(String url);

@JS('document')
external _Document get _document;

extension type _Document._(JSObject _) implements JSObject {
  external _Anchor createElement(String tag);
}

extension type _Anchor._(JSObject _) implements JSObject {
  external set href(String value);
  external set download(String value);
  external void click();
}

/// How long the object URL stays valid after the click. Revoking it at once
/// works in Chrome, but some browsers start reading the blob only after the
/// click returns; the URL is only a handle, so keeping it for a minute is
/// cheap.
const _revokeAfter = Duration(minutes: 1);

/// Hands [bytes] to the browser as a download named [fileName], of media
/// type [mimeType]: a `Blob`, an object URL and a click on an `<a download>`.
void downloadBytes(Uint8List bytes, String fileName, String mimeType) {
  final blob = _Blob([bytes.toJS].toJS, _BlobOptions(type: mimeType));
  final url = _createObjectUrl(blob);
  _document.createElement('a')
    ..href = url
    ..download = fileName
    ..click();
  Timer(_revokeAfter, () => _revokeObjectUrl(url));
}
