//! Step identity and source document checks.
use super::interface::StepIdentities;
use crate::check::errors::CheckError;
use crate::check::types::{
    ObservationBindingName, ObservationName, RefusalMessage, RefusedKind, RefusedQuery,
};
use crate::program::types::{
    CatalogDigestState, DigestBlock, DigestBuffered, DigestLength, DigestWords,
};
use crate::program::types::{LetStep, WrittenObservation};
use crate::query_syntax::types::{Expression, Joining, QuerySource, SourceReference};
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::{Attribution, OwnedSpelling, QuerySpan};
use crate::query_tokens::types::{QuerySourceId, QueryView, StepIdentity};
use crate::query_tokens::types::{QueryTrace, SourceBytes, TraceSites};
use crate::query_tokens::types::{StepIdentified, StepName};
use crate::ryo_ql_syntax::errors::QueryBundleError;
use crate::ryo_ql_syntax::types::{
    CatalogDigest, CatalogIdentity, IdentityIndex, ModuleIndex, QueryDocuments, QueryModuleCatalog,
    QueryModuleSource, RyoQlQuery, SourceDocument,
};
use instrumentation::Instruments;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The identity linking assigned to a step name, when it has one.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn identity_of(identified: StepIdentified) -> Option<StepIdentity> {
    match identified {
        StepIdentified::Assigned(identity) => Some(identity),
        StepIdentified::Unassigned => None,
    }
}

/// The step-name state for an identity that may not be assigned yet.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn identified(identity: Option<StepIdentity>) -> StepIdentified {
    match identity {
        Some(identity) => StepIdentified::Assigned(identity),
        None => StepIdentified::Unassigned,
    }
}
/// Retain a nonblank source identifier for diagnostic attribution.
pub(crate) fn source_id(id: QueryView<'_>) -> Result<QuerySourceId, QueryBundleError> {
    if <&str>::from(id).trim().is_empty() {
        Err(QueryBundleError::BlankSourceId)
    } else {
        Ok(id.into())
    }
}

/// Exact borrowed UTF-8 slice lent from the private lexeme storage.
type BorrowedSpelling<'a> = &'a str;
/// Unshared token bytes handed directly to the nominal owner by the lexer.
type TokenBytes = Box<str>;
/// Borrow a nominal query spelling without exposing its owned representation to callers.
pub(crate) fn spelling(value: &impl AsRef<OwnedSpelling>) -> BorrowedSpelling<'_> {
    &value.as_ref().0
}
/// Transfer already owned source bytes into their final nominal query field.
pub(crate) fn owned<T>(bytes: TokenBytes) -> T
where
    T: From<OwnedSpelling>,
{
    T::from(OwnedSpelling(bytes))
}

impl From<Vec<QueryTraceSite>> for QueryTrace {
    fn from(sites: Vec<QueryTraceSite>) -> Self {
        TraceSites(sites.into()).into()
    }
}
impl From<QueryView<'_>> for QuerySourceId {
    fn from(view: QueryView<'_>) -> Self {
        SourceBytes(<&str>::from(view).into()).into()
    }
}
impl std::fmt::Display for QuerySourceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().0)
    }
}
impl PartialEq for ModuleIndex {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest
    }
}
impl Eq for ModuleIndex {}
impl PartialOrd for ModuleIndex {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ModuleIndex {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if self.digest == other.digest {
            std::cmp::Ordering::Equal
        } else {
            self.modules.cmp(&other.modules)
        }
    }
}
impl std::hash::Hash for ModuleIndex {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        state.write_u64(self.digest.0[0]);
    }
}
impl PartialEq for CatalogIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref().0 == other.as_ref().0
    }
}
impl Eq for CatalogIdentity {}
impl std::hash::Hash for CatalogIdentity {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        state.write_u64(self.as_ref().0.as_ref().digest.0[0]);
    }
}
impl std::fmt::Display for RyoQlQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().root.as_ref().text.0)
    }
}
/// FIPS 180-4 SHA-256 initial hash values.
const SHA256_IV: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];
/// FIPS 180-4 SHA-256 round constants.
const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];
/// Compress one 64-byte block into the running SHA-256 state words.
fn sha256_compress(words: &mut DigestWords, block: &DigestBlock) {
    let mut schedule = [0_u32; 64];
    for (idx, chunk) in block.0.as_chunks::<4>().0.iter().enumerate() {
        if let Some(slot) = schedule.get_mut(idx) {
            *slot = u32::from_be_bytes(*chunk);
        }
    }
    for idx in 16..64 {
        let w15 = schedule.get(idx - 15).copied().unwrap_or(0);
        let w2 = schedule.get(idx - 2).copied().unwrap_or(0);
        let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3_u32);
        let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10_u32);
        let w16 = schedule.get(idx - 16).copied().unwrap_or(0);
        let w7 = schedule.get(idx - 7).copied().unwrap_or(0);
        if let Some(slot) = schedule.get_mut(idx) {
            *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
        }
    }
    let [
        mut r0,
        mut r1,
        mut r2,
        mut r3,
        mut r4,
        mut r5,
        mut r6,
        mut r7,
    ] = words.0;
    for idx in 0..64 {
        let s1 = r4.rotate_right(6) ^ r4.rotate_right(11) ^ r4.rotate_right(25);
        let ch = (r4 & r5) ^ ((!r4) & r6);
        let round_k = SHA256_K.get(idx).copied().unwrap_or(0);
        let word = schedule.get(idx).copied().unwrap_or(0);
        let temp1 = r7
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(round_k)
            .wrapping_add(word);
        let s0 = r0.rotate_right(2) ^ r0.rotate_right(13) ^ r0.rotate_right(22);
        let maj = (r0 & r1) ^ (r0 & r2) ^ (r1 & r2);
        let temp2 = s0.wrapping_add(maj);
        r7 = r6;
        r6 = r5;
        r5 = r4;
        r4 = r3.wrapping_add(temp1);
        r3 = r2;
        r2 = r1;
        r1 = r0;
        r0 = temp1.wrapping_add(temp2);
    }
    words.0[0] = words.0[0].wrapping_add(r0);
    words.0[1] = words.0[1].wrapping_add(r1);
    words.0[2] = words.0[2].wrapping_add(r2);
    words.0[3] = words.0[3].wrapping_add(r3);
    words.0[4] = words.0[4].wrapping_add(r4);
    words.0[5] = words.0[5].wrapping_add(r5);
    words.0[6] = words.0[6].wrapping_add(r6);
    words.0[7] = words.0[7].wrapping_add(r7);
}
/// Stream a UTF-8 slice into a running SHA-256 digest state.
fn sha256_update_view(state: &mut CatalogDigestState, view: QueryView<'_>) {
    let mut data = <&str>::from(view).as_bytes();
    state.total.0 = state
        .total
        .0
        .wrapping_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
    if state.buffered.0 > 0 {
        let take = (64 - state.buffered.0).min(data.len());
        if let (Some(dst), Some(src)) = (
            state
                .buffer
                .0
                .get_mut(state.buffered.0..state.buffered.0 + take),
            data.get(..take),
        ) {
            dst.copy_from_slice(src);
        }
        state.buffered.0 += take;
        data = data.get(take..).unwrap_or(&[]);
        if state.buffered.0 == 64 {
            sha256_compress(&mut state.words, &state.buffer);
            state.buffered.0 = 0;
        }
    }
    let (blocks, rem) = data.as_chunks::<64>();
    for block in blocks {
        sha256_compress(&mut state.words, &DigestBlock(*block));
    }
    if !rem.is_empty() {
        if let Some(dst) = state.buffer.0.get_mut(..rem.len()) {
            dst.copy_from_slice(rem);
        }
        state.buffered.0 = rem.len();
    }
}
/// Stream an 8-byte little-endian length prefix into a running SHA-256 digest state.
fn sha256_update_length(state: &mut CatalogDigestState, length: DigestLength) {
    let bytes = length.0.to_le_bytes();
    state.total.0 = state.total.0.wrapping_add(8);
    let mut offset = 0_usize;
    while offset < bytes.len() {
        let take = (64 - state.buffered.0).min(bytes.len() - offset);
        if let (Some(dst), Some(src)) = (
            state
                .buffer
                .0
                .get_mut(state.buffered.0..state.buffered.0 + take),
            bytes.get(offset..offset + take),
        ) {
            dst.copy_from_slice(src);
        }
        state.buffered.0 += take;
        offset += take;
        if state.buffered.0 == 64 {
            sha256_compress(&mut state.words, &state.buffer);
            state.buffered.0 = 0;
        }
    }
}
/// Finalize SHA-256 padding and pack the 256-bit digest into four 64-bit words.
fn sha256_finalize(mut state: CatalogDigestState) -> CatalogDigest {
    let bit_len = state.total.0.wrapping_mul(8);
    if let Some(slot) = state.buffer.0.get_mut(state.buffered.0) {
        *slot = 0x80;
    }
    state.buffered.0 += 1;
    if state.buffered.0 > 56 {
        if let Some(rest) = state.buffer.0.get_mut(state.buffered.0..) {
            rest.fill(0);
        }
        sha256_compress(&mut state.words, &state.buffer);
        state.buffer.0.fill(0);
    } else {
        let rest = state.buffer.0.get_mut(state.buffered.0..56);
        if let Some(slice) = rest {
            slice.fill(0);
        }
    }
    if let Some(len_slot) = state.buffer.0.get_mut(56..64) {
        len_slot.copy_from_slice(&bit_len.to_be_bytes());
    }
    sha256_compress(&mut state.words, &state.buffer);
    let pack = |hi, lo| (u64::from(hi) << 32_u32) | u64::from(lo);
    CatalogDigest([
        pack(state.words.0[0], state.words.0[1]),
        pack(state.words.0[2], state.words.0[3]),
        pack(state.words.0[4], state.words.0[5]),
        pack(state.words.0[6], state.words.0[7]),
    ])
}
/// Start a fresh SHA-256 catalog digest state.
fn new_digest_state() -> CatalogDigestState {
    CatalogDigestState {
        words: DigestWords(SHA256_IV),
        buffer: DigestBlock([0_u8; 64]),
        buffered: DigestBuffered(0),
        total: DigestLength(0),
    }
}
/// Compute a deterministic 256-bit SHA-256 digest over a UTF-8 view for vector verification.
#[cfg(test)]
pub(crate) fn sha256_view(view: QueryView<'_>) -> CatalogDigest {
    let mut state = new_digest_state();
    sha256_update_view(&mut state, view);
    sha256_finalize(state)
}
/// Compute a deterministic 256-bit length-delimited SHA-256 digest over ordered catalog modules.
fn catalog_digest(modules: &BTreeMap<QuerySourceId, QueryModuleSource>) -> CatalogDigest {
    let mut state = new_digest_state();
    sha256_update_length(
        &mut state,
        DigestLength(u64::try_from(modules.len()).unwrap_or(u64::MAX)),
    );
    for (id, source) in modules {
        for piece in [
            QueryView::from(id.as_ref().0.as_ref()),
            QueryView::from(source.as_ref().text.0.as_ref()),
        ] {
            let piece_len = u64::try_from(<&str>::from(piece).len()).unwrap_or(u64::MAX);
            sha256_update_length(&mut state, DigestLength(piece_len));
            sha256_update_view(&mut state, piece);
        }
    }
    sha256_finalize(state)
}
/// Preserve the shared trace allocation across linked origin records.
pub(crate) fn shared_trace(value: Arc<[QueryTraceSite]>) -> QueryTrace {
    TraceSites(value).into()
}
/// Lend the original import sites.
pub(crate) fn trace_sites(value: &QueryTrace) -> &[QueryTraceSite] {
    &value.as_ref().0
}
/// Lend source identity bytes without allocating.
pub(crate) fn source_text(value: &QuerySourceId) -> QueryView<'_> {
    value.as_ref().0.as_ref().into()
}
/// Create the shared index after validating document identities.
pub(crate) fn pack_catalog(
    value: BTreeMap<QuerySourceId, QueryModuleSource>,
) -> QueryModuleCatalog {
    let digest = catalog_digest(&value);
    ModuleIndex {
        modules: Arc::new(value),
        digest,
    }
    .into()
}
/// Lend indexed source documents.
pub(crate) fn indexed(value: &QueryModuleCatalog) -> &BTreeMap<QuerySourceId, QueryModuleSource> {
    &value.as_ref().modules
}
/// Construct the identity of this catalog allocation.
pub(crate) fn catalog_identity(value: QueryModuleCatalog) -> CatalogIdentity {
    IdentityIndex(value).into()
}
/// Assemble validated source identity and original bytes.
pub(crate) fn document(id: QuerySourceId, text: QueryView<'_>) -> QueryModuleSource {
    SourceDocument {
        id,
        text: SourceBytes(<&str>::from(text).into()),
    }
    .into()
}
/// Lend a document's identity.
pub(crate) fn document_id(source: &QueryModuleSource) -> &QuerySourceId {
    &source.as_ref().id
}
/// Lend a document's original bytes.
pub(crate) fn document_text(source: &QueryModuleSource) -> QueryView<'_> {
    source.as_ref().text.0.as_ref().into()
}
/// Assemble a validated root and catalog.
pub(crate) fn bundle(root: QueryModuleSource, modules: QueryModuleCatalog) -> RyoQlQuery {
    QueryDocuments { root, modules }.into()
}
/// Lend the named root.
pub(crate) fn root_document(value: &RyoQlQuery) -> &QueryModuleSource {
    &value.as_ref().root
}
/// Lend the existing shared catalog.
pub(crate) fn bundle_modules(value: &RyoQlQuery) -> &QueryModuleCatalog {
    &value.as_ref().modules
}

impl std::fmt::Display for RefusalMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().0)
    }
}
impl From<String> for ObservationBindingName {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<ObservationBindingName> for String {
    fn from(value: ObservationBindingName) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<String> for RefusalMessage {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<RefusalMessage> for String {
    fn from(value: RefusalMessage) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<String> for ObservationName {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<ObservationName> for String {
    fn from(value: ObservationName) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<CheckError> for RefusedQuery {
    fn from(value: CheckError) -> Self {
        let (kind, message, span) = match value {
            CheckError::Located { origin, error } => {
                let mut refusal = Self::from(*error);
                if refusal.origin == Attribution::Unlocated {
                    refusal.origin = Attribution::Located(origin);
                }
                return refusal;
            }
            CheckError::ObservationInputs { message } => (
                RefusedKind::Invalid,
                message,
                QuerySpan {
                    start: 0.into(),
                    end: 0.into(),
                },
            ),
            CheckError::Invalid { message, span } => (RefusedKind::Invalid, message, span),
            CheckError::Syntax { message, span } => (RefusedKind::Syntax, message, span),
            CheckError::Type { message, span } => (RefusedKind::Type, message, span),
            CheckError::UnknownRelation { name, span } => (
                RefusedKind::UnknownRelation,
                String::from(name).into(),
                span,
            ),
        };
        Self {
            kind,
            message,
            span,
            origin: Attribution::Unlocated,
        }
    }
}
impl std::fmt::Display for RefusedQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = &self.message;
        match self.kind {
            RefusedKind::Syntax => write!(f, "{message} at byte {}", usize::from(self.span.start)),
            RefusedKind::UnknownRelation => write!(f, "no relation named `{message}`"),
            RefusedKind::Invalid | RefusedKind::Type => write!(f, "{message}"),
        }
    }
}

/// Gives each definition a source-local identity and binds preceding-step references to that
/// identity. Unknown and forward references remain unresolved for validation.
fn assign_step_identities(steps: &mut [LetStep], result: &mut StepName) {
    for (place, step) in steps.iter_mut().enumerate() {
        step.name.1 = identified(Some(StepIdentity::from(
            u64::try_from(place).unwrap_or(u64::MAX),
        )));
    }
    for place in 0..steps.len() {
        let (preceding, current) = steps.split_at_mut(place);
        if let Some(step) = current.first_mut() {
            match &mut step.expression {
                Expression::Select(select) => {
                    resolve_source_step(&mut select.from, preceding);
                    if let Joining::Joined(join) = &mut select.join {
                        resolve_source_step(&mut join.source, preceding);
                    }
                }
                Expression::Call(_) => {}
            }
        }
    }
    result.1 = identified(
        steps
            .iter()
            .rev()
            .find(|candidate| candidate.name.0 == result.0)
            .and_then(|candidate| identity_of(candidate.name.1)),
    );
}

/// Resolves a step source only when an earlier definition with that name exists.
fn resolve_source_step(source: &mut QuerySource, preceding: &[LetStep]) {
    if let SourceReference::Step(reference) = &mut source.reference {
        reference.1 = identified(
            preceding
                .iter()
                .rev()
                .find(|candidate| candidate.name.0 == reference.0)
                .and_then(|candidate| identity_of(candidate.name.1)),
        );
    }
}

/// Bind references to local step identities.
#[derive(Debug)]
pub struct ProgramIdentityService<I> {
    /// Root-selected instrumentation.
    instruments: I,
}
impl<I: Instruments> ProgramIdentityService<I> {
    /// Bind identity assignment to the selected recorder.
    #[must_use = "use this binder to assign program step identities"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> StepIdentities for ProgramIdentityService<I> {
    fn assign_root(
        &self,
        steps: &mut [LetStep],
        emit: &mut StepName,
        observations: &mut [WrittenObservation],
    ) {
        let point = concat!(module_path!(), stringify!(::assign_root)).into();
        self.instruments.measure(point, || {
            assign_step_identities(steps, emit);
            for output in observations {
                output.step.1 = identified(
                    steps
                        .iter()
                        .rev()
                        .find(|step| step.name.0 == output.step.0)
                        .and_then(|step| identity_of(step.name.1)),
                );
            }
        });
    }
    fn assign_fragment(&self, steps: &mut [LetStep], result: &mut StepName) {
        assign_step_identities(steps, result);
    }
}
