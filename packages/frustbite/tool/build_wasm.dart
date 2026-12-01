import 'dart:io';

import 'build.dart' show releaseRustflags;

/// Builds `frustbite.wasm` from `native/` in release mode (`cargo build
/// --locked`) and copies it to the given path (default: `frustbite.wasm` in
/// the current directory).
///
/// `--release-paths` (the CI build that is released and published) remaps the
/// home, rustup, cargo and repository directories as `tool/build.dart` does,
/// so the module carries none of the build machine's paths.
///
/// ```sh
/// dart tool/build_wasm.dart test/frustbite.wasm
/// dart tool/build_wasm.dart --release-paths test/frustbite.wasm
/// ```
Future<void> main(List<String> rawArgs) async {
  final releasePaths = rawArgs.contains('--release-paths');
  final arguments = rawArgs.where((arg) => arg != '--release-paths').toList();
  if (arguments.length > 1 || arguments.any((arg) => arg.startsWith('-'))) {
    stderr.writeln(
      'Usage: dart tool/build_wasm.dart [--release-paths] [output.wasm]',
    );
    exit(64);
  }
  final packageDir = File.fromUri(Platform.script).absolute.parent.parent;
  final nativeDir = Directory.fromUri(packageDir.uri.resolve('../../native/'));
  final output = File(
    arguments.isEmpty ? 'frustbite.wasm' : arguments.single,
  ).absolute;

  const triple = 'wasm32-unknown-unknown';
  final process = await Process.start(
    'cargo',
    ['build', '--release', '--locked', '--target', triple],
    workingDirectory: nativeDir.path,
    mode: ProcessStartMode.inheritStdio,
    environment: {
      if (releasePaths)
        'CARGO_ENCODED_RUSTFLAGS': releaseRustflags(
          triple,
          hostEnvironment: Platform.environment,
          repositoryRoot: packageDir.parent.parent.path,
        ),
    },
  );
  final code = await process.exitCode;
  if (code != 0) exit(code);

  final built = File.fromUri(
    nativeDir.uri.resolve('target/$triple/release/frustbite.wasm'),
  );
  await output.parent.create(recursive: true);
  await built.copy(output.path);
  stdout.writeln('Built ${output.path} (${await output.length()} bytes)');
}
