# Experimental Battle.net chat

For EU/US/KR, main sign-in authenticates this chat connection and uses its server-verified account for the launcher. Restarts connect directly with saved cookies, without waiting for website-profile checks. Settings → General can disable this. Manual Disconnect pauses automatic connection for this run; errors require a deliberate retry. The collapsible sidebar stays available on game and shop pages, supports contact search, and preserves the active conversation when collapsed. Open **Chats and friends** for a larger conversation window. The connection uses the selected game region (EU, US, or KR). Blizzard may open the managed sign-in window to authorize its `app` client. This is separate from a game ticket; it uses the same private browser session.

The Rust backend implements TLS-verified Battle.net v2 framed protobuf RPC, current bindless service hashes, server web authorization challenges, account identity matching, friend subscriptions, BattleTag presence queries, incoming whispers, and outgoing whispers with server acknowledgement. Contacts and messages appear only from server responses. No online presence is fabricated. Successful send acknowledgement means the server accepted the request, not that a recipient read it.

Incoming messages request desktop attention and a generic desktop notification without including their contents. The connection continues while the chat window is closed. Loaded messages and browser callback tickets are memory-only. Server-issued renewal credentials are retained privately to reconnect without repeating browser sign-in; see authentication.md. Disconnect/sign-out clears the local conversation state. Group chat, invitations, and rich presence are not implemented.

The public EU service's TLS certificate, connection handshake, bindless RPC mode, anonymous App logon request, and returned web-auth challenge were checked without account credentials. Account authorization and friend-list loading were subsequently observed working in the local client. The contact-name query was corrected to use the current entity/key field numbers; live name resolution and actual private-conversation delivery still need confirmation. No test messages were sent. Errors remain visible in the chat window; an unavailable backend does not simulate a successful connection.

Protocol field references (independent Rust implementation; no foreign implementation source is bundled):

- https://github.com/EionRobb/purple-battlenet — legacy service hashes, method numbers, and whisper format.
- https://github.com/superp00t/gophercraft/tree/master/bnet/bgs/protocol — modern Header, connection, authentication, friends, presence, and notification field definitions.

The server-supplied challenge URL is passed to the sign-in helper through stdin, not command-line arguments. The helper accepts only HTTPS Blizzard login hosts, replaces the callback with its managed return URI, and validates the returned ticket against the signed-in account. Chat tickets, callback URLs, message contents, and contact names are not written to diagnostic logs. Certificate verification is never disabled.

Account and friend avatars are implemented and have been confirmed loading in the local client. Account presence supplies the selected numeric avatar ID; public portrait images load asynchronously from Blizzard's CDN and are cached locally. Profile queries refresh every five minutes. Unknown IDs use the generic account portrait, with a silhouette while loading. See authentication.md for limits and protocol details.


## Conversation history

Selecting a friend requests retained messages through `bgs.protocol.whisper.v2.client.WhisperService.GetWhisperHistory` (method 3). The current gateway accepts its OriginalHash `0xFEE1AA14`; its NameHash returned error 3010 (invalid service). Requests use the selected numeric account ID, 50-message descending pages, a stable microsecond time bound, and the server continuation cursor. Both chat views show loading, errors/retry, and Load older messages when another page exists. Loading older pages moves the view to the older messages.

Responses are restricted to the authenticated account and selected peer, distinguish incoming/outgoing messages, and merge by the server MessageId (epoch, position, origin). Historical pages sort chronologically; overlapping history pages do not duplicate IDs or collapse repeated text. Legacy live notifications do not contain these history IDs, so overlap with currently displayed live messages can still appear twice. Loaded history stays in memory, with a 50,000-message cap, and is cleared on explicit disconnect/sign-out. Reconnect reloads selected history. No local historical archive is written.

Live read-only requests authenticated and returned successful, empty response bodies for all four current contacts. No private contents were logged and no messages were sent. The user confirmed the missing conversations were months old. Those messages were not recovered; an empty result does not prove that the account never had a conversation. Retention, deletion and the user's other clients can affect availability. Nonempty parsing, chronological merging, account isolation and pagination overlap pass synthetic tests; real nonempty pages and pagination still need confirmation.

Primary protocol definitions:

- https://github.com/TrinityCore/TrinityCore/blob/master/src/server/proto/Client/api/client/v2/whisper_service.pb.h
- https://github.com/TrinityCore/TrinityCore/blob/master/src/server/proto/Client/api/common/v2/whisper_types.pb.h
- https://github.com/TrinityCore/TrinityCore/blob/master/src/server/proto/Client/api/common/v1/event_view_types.pb.h
