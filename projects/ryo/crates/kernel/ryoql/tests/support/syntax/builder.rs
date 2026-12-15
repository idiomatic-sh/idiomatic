//! Bind the syntax reader separately from batch admission.
use instrumentation::Off;
use ryo_ryoql::{
    ProgramIdentityService, ProgramLineService, ProgramTextService, QuerySyntaxService,
    QueryTokensService, RyoQlSyntaxEnv, RyoQlSyntaxService, Syntax,
};

struct Environment;
impl RyoQlSyntaxEnv for Environment {
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

pub(crate) fn reader() -> impl Syntax {
    RyoQlSyntaxService::<Environment>::new(
        ProgramTextService::new(
            ProgramLineService::new(
                QuerySyntaxService::new(QueryTokensService::new(Off), Off),
                QueryTokensService::new(Off),
                Off,
            ),
            ProgramIdentityService::new(Off),
            Off,
        ),
        Off,
    )
}
