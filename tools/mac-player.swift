// A pretend music player for tools/mac-shot.sh: tells macOS a song is playing, and obeys the media keys. Makes no sound.
import AppKit
import MediaPlayer

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let center = MPNowPlayingInfoCenter.default(), keys = MPRemoteCommandCenter.shared()
func say(_ playing: Bool) {
    center.nowPlayingInfo = [MPMediaItemPropertyTitle: "Neon on the water", MPMediaItemPropertyArtist: "Kaito test", MPMediaItemPropertyPlaybackDuration: 200.0,
        MPNowPlayingInfoPropertyElapsedPlaybackTime: 62.0, MPNowPlayingInfoPropertyPlaybackRate: playing ? 1.0 : 0.0]
    center.playbackState = playing ? .playing : .paused
    print(playing ? "playing" : "paused"); fflush(stdout)
}
var on = true
func set(_ v: Bool) -> MPRemoteCommandHandlerStatus { on = v; say(v); return .success }
keys.playCommand.addTarget { _ in set(true) }
keys.pauseCommand.addTarget { _ in set(false) }
keys.togglePlayPauseCommand.addTarget { _ in set(!on) }
say(true)
app.run()
