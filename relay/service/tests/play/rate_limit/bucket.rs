use bvc_relay_service::play::PlayDnsRateBucket;
use hickory_proto::op::ResponseCode;

#[test]
fn answer_buckets_fold_case_and_the_trailing_dot() {
    let randomised =
        PlayDnsRateBucket::for_response(ResponseCode::NoError, Some("Brave.PLAY.bedrockvc.stream."));
    let plain =
        PlayDnsRateBucket::for_response(ResponseCode::NoError, Some("brave.play.bedrockvc.stream"));

    assert_eq!(randomised, plain);
}

#[test]
fn refused_formerr_notimp_and_servfail_share_the_error_bucket() {
    let name = Some("brave.play.bedrockvc.stream");
    let codes = [
        ResponseCode::Refused,
        ResponseCode::FormErr,
        ResponseCode::NotImp,
        ResponseCode::ServFail,
    ];

    for code in codes {
        assert_eq!(PlayDnsRateBucket::for_response(code, name), PlayDnsRateBucket::Error);
    }
}

#[test]
fn nxdomain_shares_one_bucket_whatever_the_name() {
    let first = PlayDnsRateBucket::for_response(ResponseCode::NXDomain, Some("a.play.bedrockvc.stream"));
    let second = PlayDnsRateBucket::for_response(ResponseCode::NXDomain, Some("b.play.bedrockvc.stream"));

    assert_eq!(first, PlayDnsRateBucket::NxDomain);
    assert_eq!(second, PlayDnsRateBucket::NxDomain);
}

// NODATA is NOERROR with no records: it is counted against its name like an answer.
#[test]
fn nodata_counts_as_an_answer_for_its_name() {
    let bucket = PlayDnsRateBucket::for_response(ResponseCode::NoError, Some("brave.play.bedrockvc.stream"));

    assert_eq!(bucket, PlayDnsRateBucket::Answer("brave.play.bedrockvc.stream".to_string()));
}

#[test]
fn a_noerror_without_a_question_counts_as_an_error() {
    assert_eq!(
        PlayDnsRateBucket::for_response(ResponseCode::NoError, None),
        PlayDnsRateBucket::Error
    );
}
