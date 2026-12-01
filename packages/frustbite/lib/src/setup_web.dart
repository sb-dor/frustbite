// `dart run frustbite:setup_web` (bin/setup_web.dart): copies the
// `frustbite.wasm` that the published package carries into an app. Not
// exported; uses dart:io, so it is never part of a web build.
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';

/// The bundled module, relative to the package root, and its key in
/// `prebuilt/checksums.json`.
const _bundledWasm = 'prebuilt/web/frustbite.wasm';
const _wasmKey = 'web/frustbite.wasm';

/// Where the module goes by default, relative to the app: the directory that
/// Flutter and `webdev` serve next to the page.
const defaultWasmOut = 'web/frustbite.wasm';

/// Why `setup_web` failed. The message is for the user.
final class SetupWebException implements Exception {
  SetupWebException(this.message);

  final String message;

  @override
  String toString() => message;
}

/// Copies the `frustbite.wasm` bundled in the frustbite package at
/// [packageDir] to [out], relative to [appDir] (default
/// `web/frustbite.wasm`), after checking it against the package's
/// `prebuilt/checksums.json`. When [out] is an existing directory or ends with
/// a separator, the module goes into it as `frustbite.wasm`. A file that is
/// already identical is left alone. Returns what was done, for the user.
///
/// Throws [SetupWebException] when the package has no bundled module (a path
/// or git dependency), the module fails its checksum, without [out] the app
/// has no `web/` directory, or the file cannot be written.
String setupWeb({
  required Directory packageDir,
  required Directory appDir,
  String? out,
}) {
  final version = _packageVersion(packageDir);
  final source = File(_join(packageDir.path, _bundledWasm));
  if (!source.existsSync()) {
    throw SetupWebException(
      'This copy of frustbite (${packageDir.path}) has no bundled '
      'frustbite.wasm: only the package from pub.dev carries one. For a path '
      'or git dependency, build it from a checkout of the repository: '
      '`dart tool/build_wasm.dart <your app>/web/frustbite.wasm` in '
      'packages/frustbite (needs Rust).',
    );
  }
  final bytes = source.readAsBytesSync();
  final expected = _expectedChecksum(packageDir);
  if (sha256.convert(bytes).toString() != expected) {
    throw SetupWebException(
      '${source.path} does not match its checksum in '
      'prebuilt/checksums.json; the package in the pub cache is damaged. '
      'Run `dart pub cache repair` (or `flutter pub cache repair`) and try '
      'again.',
    );
  }

  var relative = out ?? defaultWasmOut;
  if (out == null && !Directory(_join(appDir.path, 'web')).existsSync()) {
    throw SetupWebException(
      'There is no web/ directory in ${appDir.path}. Run this command from '
      'the root of your app (the directory with its pubspec.yaml). A Flutter '
      'app without web support gets one with `flutter create --platforms web '
      '.`; for another place, pass --out <path>.',
    );
  }
  var path = File(relative).isAbsolute
      ? relative
      : _join(appDir.path, relative);
  if (relative.endsWith('/') ||
      relative.endsWith(r'\') ||
      Directory(path).existsSync()) {
    path = _join(path, 'frustbite.wasm');
    relative = _join(relative, 'frustbite.wasm');
  }
  final target = File(path);

  // Written next to the target and renamed over it, so an interrupted run
  // never leaves half a module behind; the temporary file never stays.
  final temporary = File('$path.$pid.tmp');
  try {
    final existed = target.existsSync();
    if (existed && _sameBytes(target.readAsBytesSync(), bytes)) {
      return '$relative is already up to date (frustbite $version).';
    }
    target.parent.createSync(recursive: true);
    temporary.writeAsBytesSync(bytes, flush: true);
    temporary.renameSync(path);
    return '${existed ? 'Updated' : 'Copied'} frustbite.wasm (frustbite '
        '$version) to $relative.';
  } on FileSystemException catch (e) {
    throw SetupWebException(
      'Cannot write $relative: ${e.message}'
      '${e.osError == null ? '' : ' (${e.osError!.message})'}.',
    );
  } finally {
    try {
      if (temporary.existsSync()) temporary.deleteSync();
    } on FileSystemException {
      // Best effort: the error above, if any, matters more.
    }
  }
}

String _packageVersion(Directory packageDir) {
  final pubspec = File(_join(packageDir.path, 'pubspec.yaml'));
  final match = pubspec.existsSync()
      ? RegExp(
          r'^version:\s*(\S+)',
          multiLine: true,
        ).firstMatch(pubspec.readAsStringSync())
      : null;
  if (match == null) {
    throw SetupWebException(
      'Cannot read the version of frustbite from ${pubspec.path}.',
    );
  }
  return match.group(1)!;
}

String _expectedChecksum(Directory packageDir) {
  final file = File(_join(packageDir.path, 'prebuilt/checksums.json'));
  Object? decoded;
  try {
    decoded = jsonDecode(file.readAsStringSync());
  } on Object {
    decoded = null;
  }
  final checksum = decoded is Map<String, Object?> ? decoded[_wasmKey] : null;
  if (checksum is! String) {
    throw SetupWebException(
      '${file.path} has no checksum for $_wasmKey; the package in the pub '
      'cache is damaged. Run `dart pub cache repair` (or `flutter pub cache '
      'repair`) and try again.',
    );
  }
  return checksum;
}

bool _sameBytes(List<int> a, List<int> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// Joins with `/`, which every platform's dart:io accepts.
String _join(String directory, String relative) =>
    directory.endsWith('/') || directory.endsWith(r'\')
    ? '$directory$relative'
    : '$directory/$relative';
