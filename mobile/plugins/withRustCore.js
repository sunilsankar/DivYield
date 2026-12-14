const { withAndroidManifest, withDangerousMod } = require('expo/config-plugins');
const fs = require('fs');
const path = require('path');

const PACKAGE_NAME = 'com.divyield.app';
/** Where the build script leaves the compiled core (relative to `mobile/`). */
const LIBS_DIR = 'android-libs';

const CORE_KT = `package ${PACKAGE_NAME}

/**
 * Starts the DivYield core: the Rust API that serves the app's data.
 */
object Core {
  init {
    System.loadLibrary("divyield")
  }

  external fun start(): Int
}
`;

const NETWORK_SECURITY_CONFIG = `<?xml version="1.0" encoding="utf-8"?>
<network-security-config>
  <!-- The core is served on the loopback interface. -->
  <domain-config cleartextTrafficPermitted="true">
    <domain includeSubdomains="false">127.0.0.1</domain>
    <domain includeSubdomains="false">localhost</domain>
    <domain includeSubdomains="false">10.0.2.2</domain>
  </domain-config>
</network-security-config>
`;

/** Adds the network security config that allows the loopback API. */
function withNetworkSecurityConfig(config) {
  return withAndroidManifest(config, (config) => {
    const application = config.modResults.manifest.application[0];
    application.$['android:networkSecurityConfig'] = '@xml/network_security_config';
    return config;
  });
}

/**
 * Writes the Kotlin bridge, starts the core from the application and copies
 * the compiled core into the native libraries.
 */
function withCore(config) {
  return withDangerousMod(config, ['android', async (config) => {
    const platformRoot = config.modRequest.platformProjectRoot;
    const appDir = path.join(platformRoot, 'app', 'src', 'main');
    const kotlinDir = path.join(appDir, 'java', ...PACKAGE_NAME.split('.'));

    fs.mkdirSync(kotlinDir, { recursive: true });
    fs.writeFileSync(path.join(kotlinDir, 'Core.kt'), CORE_KT);

    const mainApplication = path.join(kotlinDir, 'MainApplication.kt');
    const source = fs.readFileSync(mainApplication, 'utf8');
    if (!source.includes('Core.start()')) {
      fs.writeFileSync(
        mainApplication,
        source.replace('super.onCreate()', 'super.onCreate()\n    Core.start()')
      );
    }

    const xmlDir = path.join(appDir, 'res', 'xml');
    fs.mkdirSync(xmlDir, { recursive: true });
    fs.writeFileSync(path.join(xmlDir, 'network_security_config.xml'), NETWORK_SECURITY_CONFIG);

    // The compiled core (built by tools/build-android-libs.sh).
    const libsDir = path.join(config.modRequest.projectRoot, LIBS_DIR);
    if (fs.existsSync(libsDir)) {
      for (const abi of fs.readdirSync(libsDir)) {
        const from = path.join(libsDir, abi);
        const to = path.join(appDir, 'jniLibs', abi);
        fs.mkdirSync(to, { recursive: true });
        for (const file of fs.readdirSync(from)) {
          fs.copyFileSync(path.join(from, file), path.join(to, file));
        }
      }
    }

    return config;
  }]);
}

module.exports = function withRustCore(config) {
  return withNetworkSecurityConfig(withCore(config));
};
