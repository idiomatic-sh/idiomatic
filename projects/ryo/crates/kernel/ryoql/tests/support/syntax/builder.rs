//! Bind the syntax reader separately from batch admission.
use instrumentation::Off;
use ryo_ryoql::{RyoQlSyntaxEnv, RyoQlSyntaxService, Syntax};

struct Environment;
impl RyoQlSyntaxEnv for Environment {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

pub(crate) fn reader() -> impl Syntax {
    RyoQlSyntaxService::<Environment>::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
                ryo_ryoql::QueryTokensService::new(Off),
                Off,
            ),
            ryo_ryoql::ProgramIdentityService::new(Off),
            Off,
        ),
        Off,
    )
}
