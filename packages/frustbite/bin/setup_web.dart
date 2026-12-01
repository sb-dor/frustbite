// Copies the frustbite.wasm bundled in the frustbite package into a web app.
//
//   dart run frustbite:setup_web [--out <path>]
//
// Run it from the root of the app, after `pub get` and again after every
// frustbite upgrade. See https://sb-dor.github.io/frustbite/webassembly.
import 'dart:io';
import 'dart:isolate';

import 'package:frustbite/src/setup_web.dart';

const _usage =
    '''
Copies frustbite.wasm, bundled in the frustbite package, into your web app.

Usage: dart run frustbite:setup_web [--out <path>]

Run it from the root of your app (the directory with its pubspec.yaml), and
again after every frustbite upgrade: the module must match the package version.

  --out <path>   The file to write, relative to the app; a directory gets
                 frustbite.wasm inside. Default: $defaultWasmOut
  -h, --help     Show this help.

Then call `await Frustbite.initialize();` before using frustbite on the web.
Guide: https://sb-dor.github.io/frustbite/webassembly''';

Future<void> main(List<String> args) async {
  String? out;
  for (var i = 0; i < args.length; i++) {
    switch (args[i]) {
      case '-h' || '--help':
        stdout.writeln(_usage);
        return;
      case '--out' when i + 1 < args.length && args[i + 1].isNotEmpty:
        out = args[++i];
      case final arg when arg.startsWith('--out=') && arg.length > 6:
        out = arg.substring(6);
      case '--out' || '--out=':
        stderr
          ..writeln('setup_web: --out needs a path')
          ..writeln()
          ..writeln(_usage);
        exitCode = 64;
        return;
      default:
        stderr
          ..writeln('setup_web: unexpected argument ${args[i]}')
          ..writeln()
          ..writeln(_usage);
        exitCode = 64;
        return;
    }
  }

  final library = await Isolate.resolvePackageUri(
    Uri.parse('package:frustbite/frustbite.dart'),
  );
  // lib/frustbite.dart -> the package root.
  final packageDir = File.fromUri(library!).parent.parent;
  try {
    stdout.writeln(
      setupWeb(packageDir: packageDir, appDir: Directory.current, out: out),
    );
  } on SetupWebException catch (e) {
    stderr.writeln('setup_web: $e');
    exitCode = 1;
  } on FileSystemException catch (e) {
    stderr.writeln('setup_web: $e');
    exitCode = 1;
  }
}
