// Android Sharing Shortcuts (decisions D44): the share-target definitions live in the native module's
// res/xml/kitedrop_shortcuts.xml; Android reads them from the launcher activity's
// `android.app.shortcuts` meta-data ("Create shortcuts", developer.android.com).
const { AndroidConfig, withAndroidManifest } = require('expo/config-plugins');

module.exports = function withShareShortcuts(config) {
  return withAndroidManifest(config, (c) => {
    const main = AndroidConfig.Manifest.getMainActivityOrThrow(c.modResults);
    const meta = (main['meta-data'] ?? []).filter((m) => m.$['android:name'] !== 'android.app.shortcuts');
    meta.push({ $: { 'android:name': 'android.app.shortcuts', 'android:resource': '@xml/kitedrop_shortcuts' } });
    main['meta-data'] = meta;
    return c;
  });
};
