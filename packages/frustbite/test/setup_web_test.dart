@TestOn('vm')
library;

import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:path/path.dart' as p;
import 'package:test/test.dart';

import 'package:frustbite/src/setup_web.dart';

void main() {
  late Directory scratch;
  late Directory package;
  late Directory app;
  final wasm = utf8.encode('\u0000asm bundled module');

  /// A frustbite package as pub.dev ships it: a pubspec, the bundled wasm
  /// and its checksum.
  void fakePackage({List<int>? bytes, Map<String, String>? checksums}) {
    File(p.join(package.path, 'pubspec.yaml'))
      ..createSync(recursive: true)
      ..writeAsStringSync('name: frustbite\nversion: 9.8.7\n');
    File(p.join(package.path, 'prebuilt', 'web', 'frustbite.wasm'))
      ..createSync(recursive: true)
      ..writeAsBytesSync(bytes ?? wasm);
    File(p.join(package.path, 'prebuilt', 'checksums.json')).writeAsStringSync(
      jsonEncode(
        checksums ?? {'web/frustbite.wasm': sha256.convert(wasm).toString()},
      ),
    );
  }

  Matcher fails(Matcher message) => throwsA(
    isA<SetupWebException>().having((e) => e.message, 'message', message),
  );

  File inApp(String path) => File(p.join(app.path, path));

  /// The leftover temporary files in [dir] of the app.
  List<String> leftovers(String dir) => [
    for (final entity in Directory(p.join(app.path, dir)).listSync())
      if (entity.path.endsWith('.tmp')) p.basename(entity.path),
  ];

  setUp(() {
    scratch = Directory.systemTemp.createTempSync('frustbite_setup_web_');
    package = Directory(p.join(scratch.path, 'frustbite-9.8.7'))..createSync();
    app = Directory(p.join(scratch.path, 'app'))..createSync();
    Directory(p.join(app.path, 'web')).createSync();
  });
  tearDown(() => scratch.deleteSync(recursive: true));

  test('copies the bundled wasm into web/', () {
    fakePackage();
    final message = setupWeb(packageDir: package, appDir: app);
    expect(inApp('web/frustbite.wasm').readAsBytesSync(), wasm);
    expect(message, allOf(contains('9.8.7'), contains('web/frustbite.wasm')));
  });

  test('a second run leaves an identical file alone', () {
    fakePackage();
    setupWeb(packageDir: package, appDir: app);
    final before = inApp('web/frustbite.wasm').lastModifiedSync();
    final message = setupWeb(packageDir: package, appDir: app);
    expect(message, contains('up to date'));
    expect(inApp('web/frustbite.wasm').lastModifiedSync(), before);
    expect(leftovers('web'), isEmpty);
  });

  test('replaces the wasm of another version', () {
    fakePackage();
    inApp('web/frustbite.wasm').writeAsStringSync('an older module');
    final message = setupWeb(packageDir: package, appDir: app);
    expect(inApp('web/frustbite.wasm').readAsBytesSync(), wasm);
    expect(message, contains('Updated'));
    expect(leftovers('web'), isEmpty);
  });

  test('out is relative to the app and gets its directories', () {
    fakePackage();
    setupWeb(packageDir: package, appDir: app, out: 'public/wasm/f.wasm');
    expect(inApp('public/wasm/f.wasm').readAsBytesSync(), wasm);
  });

  test('a directory as out gets frustbite.wasm inside', () {
    fakePackage();
    final message = setupWeb(packageDir: package, appDir: app, out: 'web/');
    expect(inApp('web/frustbite.wasm').readAsBytesSync(), wasm);
    expect(message, contains('web/frustbite.wasm'));

    Directory(p.join(app.path, 'public')).createSync();
    setupWeb(packageDir: package, appDir: app, out: 'public');
    expect(inApp('public/frustbite.wasm').readAsBytesSync(), wasm);
    expect(leftovers('web'), isEmpty);
    expect(leftovers('public'), isEmpty);
  });

  test('a write error is a SetupWebException and leaves nothing', () {
    fakePackage();
    // The target's parent is a file, so the directory cannot be created.
    inApp('web/taken').writeAsStringSync('x');
    expect(
      () => setupWeb(
        packageDir: package,
        appDir: app,
        out: 'web/taken/frustbite.wasm',
      ),
      fails(contains('Cannot write web/taken/frustbite.wasm')),
    );
    expect(leftovers('web'), isEmpty);
  });

  test('without web/ and out, it says how to add the web platform', () {
    fakePackage();
    Directory(p.join(app.path, 'web')).deleteSync();
    expect(
      () => setupWeb(packageDir: package, appDir: app),
      fails(
        allOf(contains('web/'), contains('flutter create --platforms web')),
      ),
    );
  });

  test('a package without the bundled wasm points at build_wasm', () {
    File(p.join(package.path, 'pubspec.yaml'))
      ..createSync(recursive: true)
      ..writeAsStringSync('name: frustbite\nversion: 9.8.7\n');
    expect(
      () => setupWeb(packageDir: package, appDir: app),
      fails(contains('tool/build_wasm.dart')),
    );
    expect(inApp('web/frustbite.wasm').existsSync(), isFalse);
  });

  test('a wasm that fails its checksum is not copied', () {
    fakePackage(bytes: utf8.encode('tampered'));
    expect(
      () => setupWeb(packageDir: package, appDir: app),
      fails(contains('dart pub cache repair')),
    );
    expect(inApp('web/frustbite.wasm').existsSync(), isFalse);
  });

  test('a checksums.json without the wasm entry fails', () {
    fakePackage(checksums: {'macos-arm64/libfrustbite.dylib': 'a'});
    expect(
      () => setupWeb(packageDir: package, appDir: app),
      fails(contains('web/frustbite.wasm')),
    );
    expect(inApp('web/frustbite.wasm').existsSync(), isFalse);
  });

  // Each run compiles the script and runs the workspace build hook first.
  group('dart run frustbite:setup_web', timeout: const Timeout.factor(4), () {
    Future<ProcessResult> run(List<String> args) => Process.run(
      Platform.resolvedExecutable,
      ['run', 'bin/setup_web.dart', ...args],
    );

    test('--help prints the usage', () async {
      final result = await run(['--help']);
      expect(result.exitCode, 0);
      expect(result.stdout, contains('dart run frustbite:setup_web'));
    });

    test('an unknown argument or a bare --out is a usage error', () async {
      final result = await run(['--nope']);
      expect(result.exitCode, 64);
      expect(result.stderr, contains('--nope'));
      final bare = await run(['--out']);
      expect(bare.exitCode, 64);
      expect(bare.stderr, contains('--out needs a path'));
    });

    // The checkout has no prebuilt/: the command explains the source build.
    test(
      'in a checkout it fails with the build_wasm hint',
      skip: File('prebuilt/web/frustbite.wasm').existsSync()
          ? 'this copy carries the bundled wasm'
          : false,
      () async {
        final result = await run(['--out=${p.join(scratch.path, 'x.wasm')}']);
        expect(result.exitCode, 1);
        expect(result.stderr, contains('tool/build_wasm.dart'));
      },
    );
  });
}
