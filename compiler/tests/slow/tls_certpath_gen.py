#!/usr/bin/env python3
"""Generates `tls_certpath.sq.in`: the corpus of certificate paths of 9.275 and the tests that run it.

    python3 tls_certpath_gen.py OUT.sq.in [--openssl] [--only=CAT,CAT] [--keep=OLD.sq.in]

`--keep` keeps the roots and the chain of every case that OLD has (only the category and the expected answer come from here), so a file changes where a rule did;
the cases in `REDO` and the new ones are made fresh. The category `limbo` (9.439) holds the cases made after the run of x509-limbo (`tls_limbo.sq.in`).

Needs Python's `cryptography` (41 or later); `--openssl` also runs `openssl verify` on every case and lists the cases where its
answer differs from the one expected here (the verdicts are derived by hand from RFC 5280 6.1, RFC 8446 4.4.2 and the
rules of `std.tls`; OpenSSL is an oracle only where it agrees on what it checks, so the list is read, not asserted).
Every chain is made fresh (keys are random), so the output changes on every run; the file under version control is one
output. All dates are fixed (certificates from 2025 to 2125, the clock at 2030) so the cases do not age.
"""
import base64
import datetime
import ipaddress
import subprocess
import sys
import tempfile
import os

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa
from cryptography.x509.oid import ExtendedKeyUsageOID as EKU
from cryptography.x509.oid import NameOID, ObjectIdentifier

NOW = "20300101000000"
NOW_DT = datetime.datetime(2030, 1, 1)
T0 = datetime.datetime(2025, 1, 1)
T1 = datetime.datetime(2125, 1, 1)
P1 = "1.3.6.1.4.1.99999.1"
P2 = "1.3.6.1.4.1.99999.2"
P3 = "1.3.6.1.4.1.99999.3"
ANY = "2.5.29.32.0"

CASES = []
# Cases whose chain changed with a rule (see `--keep` in `main`).
REDO = {"ok: a leaf without a subject and a name is free of directory name constraints"}
# Differences from `openssl verify` that are decided and stay (`--openssl` lists them apart from the others).
# 9.295: a certificate that carries the host name only in its common name is refused (RFC 9525, no fallback); OpenSSL falls back.
ACCEPTED = {
    "reject: a leaf with no alternative names is not for the host in its common name",
    "reject: a leaf with no alternative names, the host in its common name, under a permitting constraint",
}


class C:
    """A certificate made here, with its key."""

    def __init__(self, cert, key):
        self.cert = cert
        self.key = key
        self.der = cert.public_bytes(serialization.Encoding.DER)
        self.subject = cert.subject


def ec_key():
    return ec.generate_private_key(ec.SECP256R1())


def name(cn, *more):
    """A Name: the attributes of `more` ((oid, text) pairs) in order, then the common name when given."""
    attrs = [x509.NameAttribute(o, v) for o, v in more]
    if cn:
        attrs.append(x509.NameAttribute(NameOID.COMMON_NAME, cn))
    return x509.Name(attrs)


def make(subject, issuer=None, key=None, exts=(), nb=T0, na=T1, hash=hashes.SHA256(), signer=None, issuer_name=None):
    """A certificate: self-signed when `issuer` is None. `exts`: (extension, critical) pairs."""
    if isinstance(subject, str):
        subject = name(subject)
    key = key or ec_key()
    b = (
        x509.CertificateBuilder()
        .subject_name(subject)
        .issuer_name(issuer_name or (issuer.subject if issuer else subject))
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(nb)
        .not_valid_after(na)
    )
    for e, crit in exts:
        b = b.add_extension(e, crit)
    s = signer or (issuer.key if issuer else key)
    return C(b.sign(s, hash), key)


def ku_ca():
    return x509.KeyUsage(False, False, False, False, False, True, True, False, False)


def ku(sign=True, enc=False, cert_sign=False):
    return x509.KeyUsage(sign, False, enc, False, False, cert_sign, False, False, False)


def ca_exts(pathlen=None, ca=True, key_usage=None, extra=()):
    e = []
    if ca is not None:
        e.append((x509.BasicConstraints(ca=ca, path_length=pathlen), True))
    e.append((key_usage or ku_ca(), True)) if key_usage is not False else None
    return e + list(extra)


def root(cn="Root", extra=(), **kw):
    return make(cn, None, exts=ca_exts(extra=extra, **kw))


def inter(issuer, cn="Inter", extra=(), nb=T0, na=T1, **kw):
    return make(cn, issuer, exts=ca_exts(extra=extra, **kw), nb=nb, na=na)


def dns(*n):
    return [x509.DNSName(x) for x in n]


HOST = "host.example.test"


def leaf(issuer, sans=None, cn=HOST, eku=(EKU.SERVER_AUTH,), key_usage=None, extra=(), nb=T0, na=T1, bc=False, hash=hashes.SHA256(), subject=None, key=None):
    e = []
    if bc is not None:
        e.append((x509.BasicConstraints(ca=bc, path_length=None), True))
    e.append((key_usage or ku(), True)) if key_usage is not False else None
    if eku is not None:
        e.append((x509.ExtendedKeyUsage(list(eku)), False))
    if sans is None:
        sans = dns(HOST)
    if sans:
        e.append((x509.SubjectAlternativeName(sans), False))
    return make(subject if subject is not None else cn, issuer, exts=e + list(extra), nb=nb, na=na, hash=hash, key=key)


def der(tag, content):
    n = len(content)
    if n < 128:
        h = bytes([tag, n])
    else:
        lb = n.to_bytes((n.bit_length() + 7) // 8, "big")
        h = bytes([tag, 0x80 | len(lb)]) + lb
    return h + content


def _oid(o):
    parts = [int(x) for x in o.split(".")]
    body = bytes([parts[0] * 40 + parts[1]])
    for p in parts[2:]:
        chunk = [p & 0x7F]
        p >>= 7
        while p:
            chunk.append(0x80 | (p & 0x7F))
            p >>= 7
        body += bytes(reversed(chunk))
    return der(6, body)


def raw_ext(oid, value, critical=True):
    return (x509.UnrecognizedExtension(ObjectIdentifier(oid), value), critical)


def policies(*oids, crit=False):
    return (x509.CertificatePolicies([x509.PolicyInformation(ObjectIdentifier(o), None) for o in oids]), crit)


def pol_constraints(require=None, inhibit=None):
    return (x509.PolicyConstraints(require, inhibit), True)


def inhibit_any(n):
    return (x509.InhibitAnyPolicy(n), True)


def mappings(*pairs, crit=False):
    return raw_ext("2.5.29.33", der(48, b"".join(der(48, _oid(a) + _oid(b)) for a, b in pairs)), crit)


def nc(permitted=None, excluded=None, crit=True):
    return (x509.NameConstraints(permitted, excluded), crit)


def dirname(*pairs):
    return x509.DirectoryName(name(None, *pairs))


def b64(c):
    return base64.b64encode(c.der if isinstance(c, C) else c).decode()


def case(nm, cat, expect, roots, chain, host=HOST, now=NOW):
    """`expect`: "ok" or text the error contains."""
    assert nm not in [c[0] for c in CASES], nm
    CASES.append((nm, cat, expect, host, now, list(roots), list(chain)))


def simple(nm, cat, expect, mk_inter, mk_leaf, host=HOST, now=NOW, order=None):
    """Root -> intermediate (made by `mk_inter(root)`) -> leaf (made by `mk_leaf(inter)`)."""
    r = root()
    i = mk_inter(r)
    lf = mk_leaf(i)
    chain = [lf, i] if order is None else order(lf, i, r)
    case(nm, cat, expect, [r], chain, host, now)


# ---------------------------------------------------------------- the cases
def basic():
    r = root()
    i = inter(r)
    lf = leaf(i)
    case("ok: root, intermediate, leaf", "basic", "ok", [r], [lf, i])
    r2 = root()
    case("ok: root issues the leaf", "basic", "ok", [r2], [leaf(r2)])
    r3 = root()
    i1 = inter(r3, "I1")
    i2 = inter(i1, "I2")
    case("ok: two intermediates", "basic", "ok", [r3], [leaf(i2), i2, i1])
    # RSA root and intermediate, ECDSA leaf; and RSA all through
    rk = rsa.generate_private_key(65537, 2048)
    rr = make("RSA Root", None, key=rk, exts=ca_exts())
    ri = make("RSA Inter", rr, key=rsa.generate_private_key(65537, 2048), exts=ca_exts())
    case("ok: RSA root and intermediate, SHA-256", "basic", "ok", [rr], [leaf(ri), ri])
    rsa_leaf = leaf(ri, key=rsa.generate_private_key(65537, 2048))
    case("ok: RSA all through", "basic", "ok", [rr], [rsa_leaf, ri])
    case("ok: a leaf for an IP address", "basic", "ok", [r], [leaf(i, sans=[x509.IPAddress(ipaddress.ip_address("192.0.2.1"))], cn="ip"), i], host="192.0.2.1")
    case("ok: a wildcard leaf", "basic", "ok", [r], [leaf(i, sans=dns("*.example.test")), i], host="a.example.test")
    case("ok: the host in capitals", "basic", "ok", [r], [lf, i], host="HOST.Example.TEST")
    case("reject: another host", "basic", "is not for", [r], [lf, i], host="other.example.test")
    case("reject: the wildcard stands for one label only", "basic", "is not for", [r], [leaf(i, sans=dns("*.example.test")), i], host="a.b.example.test")
    case("reject: a wildcard is not the whole of a label", "basic", "is not for", [r], [leaf(i, sans=dns("h*t.example.test")), i], host="host.example.test")
    case("reject: a wildcard in the middle of the name", "basic", "is not for", [r], [leaf(i, sans=dns("host.*.test")), i], host="host.example.test")
    case("reject: a wildcard over a top level domain", "basic", "is not for", [r], [leaf(i, sans=dns("*.test")), i], host="a.test")
    case("reject: the wildcard does not stand for nothing", "basic", "is not for", [r], [leaf(i, sans=dns("*.example.test")), i], host="example.test")
    case("reject: an address is not matched by a DNS name", "basic", "is not for", [r], [leaf(i, sans=dns("192.0.2.1")), i], host="192.0.2.1")
    other = root("Other Root")
    case("reject: a root that is not trusted", "basic", "no trusted root", [other], [lf, i])
    case("reject: no roots", "basic", "no trusted root", [], [lf, i])
    forged_leaf = make(name(HOST), None, exts=[(x509.SubjectAlternativeName(dns(HOST)), False), (x509.BasicConstraints(False, None), True)], issuer_name=i.subject, signer=ec_key())
    case("reject: a leaf signed by another key than the issuer's", "basic", "no trusted root", [r], [forged_leaf, i])
    forged_inter = make("Inter", None, key=i.key, exts=ca_exts(), issuer_name=r.subject, signer=ec_key())
    case("reject: an intermediate signed by another key than the root's", "basic", "no trusted root", [r], [lf, forged_inter])
    case("reject: only the leaf, its issuer missing", "basic", "no trusted root", [r], [lf])
    case("reject: no certificate for the leaf (an empty chain is refused before)", "basic", "no certificate", [r], [])


def validity():
    r = root()
    i = inter(r)
    d = datetime.datetime
    case("reject: the leaf is expired", "validity", "is not valid now", [r], [leaf(i, nb=d(2025, 1, 1), na=d(2029, 12, 31)), i])
    case("reject: the leaf is not valid yet", "validity", "is not valid now", [r], [leaf(i, nb=d(2030, 1, 2), na=d(2031, 1, 1)), i])
    ie = inter(r, "Old Inter", nb=d(2025, 1, 1), na=d(2029, 6, 1))
    case("reject: the intermediate is expired", "validity", "the certificate of Old Inter is not valid now", [r], [leaf(ie), ie])
    iy = inter(r, "Young Inter", nb=d(2031, 1, 1), na=d(2040, 1, 1))
    case("reject: the intermediate is not valid yet", "validity", "the certificate of Young Inter is not valid now", [r], [leaf(iy), iy])
    i1 = inter(r, "I1")
    i2e = inter(i1, "I2 Old", nb=d(2025, 1, 1), na=d(2028, 1, 1))
    case("reject: the lower of two intermediates is expired", "validity", "the certificate of I2 Old is not valid now", [r], [leaf(i2e), i2e, i1])
    case("ok: a leaf valid from the second before to the second after", "validity", "ok", [r], [leaf(i, nb=d(2029, 12, 31, 23, 59, 59), na=d(2030, 1, 1, 0, 0, 1)), i])
    case("ok: a certificate until the very second", "validity", "ok", [r], [leaf(i, nb=d(2025, 1, 1), na=d(2030, 1, 1, 0, 0, 0)), i])
    case("reject: a certificate one second past", "validity", "is not valid now", [r], [leaf(i, nb=d(2025, 1, 1), na=d(2029, 12, 31, 23, 59, 59)), i])
    case("ok: dates past 2049 (GeneralizedTime)", "validity", "ok", [r], [leaf(i, nb=d(2029, 1, 1), na=d(2099, 1, 1)), i])


def chains():
    r = root()
    i = inter(r)
    lf = leaf(i)
    other = root("Other Root")
    oi = inter(other, "Other Inter")
    stranger = leaf(oi, sans=dns("stranger.test"), cn="stranger.test")
    case("ok: the root is sent too", "chain", "ok", [r], [lf, i, r])
    case("ok: an unrelated certificate is sent too", "chain", "ok", [r], [lf, oi, i])
    case("ok: a certificate that is not one is sent too", "chain", "ok", [r], [lf, b"\x30\x03\x02\x01\x00", i])
    case("ok: a certificate with an unknown critical extension that is not used is sent too", "chain", "ok", [r],
         [lf, make("Weird", other, exts=[raw_ext("1.3.6.1.4.1.99999.9", der(5, b""), True)]).der, i])
    case("ok: the same certificate twice", "chain", "ok", [r], [lf, i, i, lf])
    i1 = inter(r, "I1")
    i2 = inter(i1, "I2")
    l2 = leaf(i2)
    case("ok: the intermediates in the wrong order", "chain", "ok", [r], [l2, i1, i2])
    case("ok: the intermediates with the root between them", "chain", "ok", [r], [l2, i1, r, i2])
    case("reject: the leaf is not first", "chain", "is not for", [r], [i, lf])
    case("reject: the intermediate first, the leaf after it", "chain", "is not for", [r], [i1, i2, l2])
    case("reject: a certificate in the chain does not make up for a missing intermediate", "chain", "no trusted root issued the certificate of host.example.test", [r], [l2, i, stranger.der])
    # a self-signed certificate that is not trusted, sent at the end
    ss = root("Self Signed Top")
    ssi = inter(ss, "Under Self Signed")
    case("reject: the chain ends in a root that is not trusted", "chain", "no trusted root", [r], [leaf(ssi), ssi, ss])
    # loops: two certificates that issue each other
    ka, kb = ec_key(), ec_key()
    a = make("Loop A", None, key=ka, exts=ca_exts(), issuer_name=name("Loop B"), signer=kb)
    b = make("Loop B", None, key=kb, exts=ca_exts(), issuer_name=name("Loop A"), signer=ka)
    la = leaf(a)
    case("reject: two certificates that issue each other", "chain", "loops", [r], [la, a, b])
    case("reject: a loop of three", "chain", "loops", [r], loop3())
    case("reject: a loop under a root that is trusted for nothing else", "chain", "loops", [other], [la, b, a])
    # cross-signed intermediates: the same name and key under two roots, one expired
    ik = ec_key()
    good = make("Cross Inter", r, key=ik, exts=ca_exts())
    old = make("Cross Inter", r, key=ik, exts=ca_exts(), nb=datetime.datetime(2025, 1, 1), na=datetime.datetime(2026, 1, 1))
    cl = leaf(good)
    case("ok: an expired copy of the intermediate first, the good one after", "chain", "ok", [r], [cl, old, good])
    case("ok: the good copy first", "chain", "ok", [r], [cl, good, old])
    nb = make("Cross Inter", other, key=ik, exts=ca_exts())
    case("ok: the same intermediate under another root that is not trusted", "chain", "ok", [r], [cl, nb, good])
    case("reject: the same intermediate under another root only", "chain", "no trusted root", [r], [cl, nb])
    case("ok: the same intermediate under two roots, both trusted", "chain", "ok", [other, r], [cl, nb])
    case("ok: a root of the store is also the intermediate", "chain", "ok", [i], [lf])
    # many certificates with the name of the issuer, none of them its key: the search stops at a bound
    hub = inter(r, "Hub")
    junk = make("Hub", None, exts=ca_exts(), issuer_name=name("Elsewhere"))
    case("reject: many certificates with the issuer's name and another key", "chain", "too many certificates", [r], [leaf(hub)] + [junk] * 45 + [hub])
    case("ok: a few certificates with the issuer's name and another key", "chain", "ok", [r], [leaf(hub)] + [junk] * 5 + [hub])
    # lengths
    prev = r
    mids = []
    for k in range(8):
        prev = inter(prev, "Deep %d" % k)
        mids.append(prev)
    case("ok: eight intermediates", "chain", "ok", [r], [leaf(prev)] + mids[::-1])
    prev = r
    mids = []
    for k in range(11):
        prev = inter(prev, "Long %d" % k)
        mids.append(prev)
    case("reject: eleven intermediates", "chain", "too long", [r], [leaf(prev)] + mids[::-1])


def loop3():
    ks = [ec_key() for _ in range(3)]
    names = ["Ring 0", "Ring 1", "Ring 2"]
    cs = []
    for k in range(3):
        cs.append(make(names[k], None, key=ks[k], exts=ca_exts(), issuer_name=name(names[(k + 1) % 3]), signer=ks[(k + 1) % 3]))
    return [leaf(cs[0]), cs[0], cs[1], cs[2]]


def sign_with(c, issuer, oid, hash):
    """The certificate `c` signed again by the RSA key of `issuer` with the hash `hash` (named in the certificate by `oid`, an RSA PKCS #1 algorithm): the
    library does not sign with SHA-1 or MD5 in certificates, so the DER is edited."""
    from cryptography.hazmat.primitives.asymmetric import padding

    tbs = elements(elements(c.der)[0][2])[0][2]
    parts = elements(tbs)
    alg = der(0x30, _oid(oid) + der(5, b""))
    k = [n for n, (t, _, _) in enumerate(parts) if t == 0x30][0]  # the first SEQUENCE: the signature algorithm
    parts[k] = (0x30, alg, b"")
    new_tbs = der(0x30, b"".join(e for _, e, _ in parts))
    sig = issuer.key.sign(new_tbs, padding.PKCS1v15(), hash)
    out = der(0x30, new_tbs + alg + der(3, b"\x00" + sig))
    return C(x509.load_der_x509_certificate(out), c.key)


def algorithms():
    r = root()
    i = inter(r)
    ks = rsa.generate_private_key(65537, 2048)
    rr = make("RSA SHA1 Root", None, key=ks, exts=ca_exts())
    # SHA-1 signature on an intermediate by the root
    i1 = sign_with(make("Sha1 Inter", rr, key=ec_key(), exts=ca_exts()), rr, "1.2.840.113549.1.1.5", hashes.SHA1())
    case("reject: an intermediate signed with SHA-1", "algorithm", "signed with an algorithm that is not accepted", [rr], [leaf(i1), i1])
    i2 = make("Sha256 Inter", rr, key=rsa.generate_private_key(65537, 2048), exts=ca_exts())
    l1 = sign_with(leaf(i2, key=rsa.generate_private_key(65537, 2048)), i2, "1.2.840.113549.1.1.5", hashes.SHA1())
    case("reject: a leaf signed with SHA-1", "algorithm", "signed with an algorithm that is not accepted", [rr], [l1, i2])
    i3 = sign_with(make("Md5 Inter", rr, key=ec_key(), exts=ca_exts()), rr, "1.2.840.113549.1.1.4", hashes.MD5())
    case("reject: an intermediate signed with MD5", "algorithm", "signed with an algorithm that is not accepted", [rr], [leaf(i3), i3])
    skey = rsa.generate_private_key(65537, 2048)
    sr0 = make("Sha1 Root", None, exts=ca_exts(), key=skey)
    sr = sign_with(sr0, sr0, "1.2.840.113549.1.1.5", hashes.SHA1())
    si = make("Under Sha1 Root", sr, exts=ca_exts())
    case("ok: the root itself signed with SHA-1 (a root is not validated)", "algorithm", "ok", [sr], [leaf(si), si])
    r384 = make("P384 Root", None, key=ec.generate_private_key(ec.SECP384R1()), exts=ca_exts(), hash=hashes.SHA384())
    i384 = make("P384 Inter", r384, key=ec_key(), exts=ca_exts(), hash=hashes.SHA384())
    case("ok: P-384 root and SHA-384", "algorithm", "ok", [r384], [leaf(i384), i384])


def authority():
    cat = "authority"
    simple("reject: the intermediate has no basic constraints", cat, "is not a certificate authority",
           lambda r: make("NoBC", r, exts=[(ku_ca(), True)]), lambda i: leaf(i))
    simple("reject: the intermediate is not a CA", cat, "is not a certificate authority",
           lambda r: make("NotCA", r, exts=ca_exts(ca=False)), lambda i: leaf(i))
    simple("reject: the intermediate may not sign certificates (key usage)", cat, "is not a certificate authority",
           lambda r: make("NoSign", r, exts=ca_exts(key_usage=ku(sign=True))), lambda i: leaf(i))
    simple("ok: an intermediate without key usage", cat, "ok",
           lambda r: make("NoKU", r, exts=ca_exts(key_usage=False)), lambda i: leaf(i))
    simple("reject: the leaf is a certificate authority", cat, "is a certificate authority",
           lambda r: inter(r), lambda i: leaf(i, bc=True))
    r = root()
    i = inter(r)
    leafy = make("Leafy", i, exts=[(x509.BasicConstraints(False, None), True), (ku(), True), (x509.SubjectAlternativeName(dns("x.test")), False)])
    case("reject: the end certificate is used as a CA", cat, "Leafy is not a certificate authority", [r], [leaf(leafy), leafy, i])
    # path length
    r = root()
    p0 = inter(r, "Pl0", pathlen=0)
    p0b = inter(p0, "Below Pl0")
    case("ok: a path length of 0 and the leaf below", cat, "ok", [r], [leaf(p0), p0])
    case("reject: a path length of 0 and an intermediate below", cat, "the chain below Pl0 is too long", [r], [leaf(p0b), p0b, p0])
    p1 = inter(r, "Pl1", pathlen=1)
    p1b = inter(p1, "Below Pl1")
    p1c = inter(p1b, "Below Below Pl1")
    case("ok: a path length of 1 and one intermediate below", cat, "ok", [r], [leaf(p1b), p1b, p1])
    case("reject: a path length of 1 and two intermediates below", cat, "the chain below Pl1 is too long", [r], [leaf(p1c), p1c, p1b, p1])
    r0 = root("Root Pl0", pathlen=0)
    ri = inter(r0, "Under Root Pl0")
    case("ok: a root with a path length of 0 issues the leaf", cat, "ok", [r0], [leaf(r0)])
    case("reject: the path length of the root", cat, "the chain below Root Pl0 is too long", [r0], [leaf(ri), ri])
    # a self-issued certificate (the same name for subject and issuer) does not count
    k1 = ec_key()
    s0 = make("Roll", r, key=k1, exts=ca_exts(pathlen=0))
    s1 = make("Roll", None, key=ec_key(), exts=ca_exts(), issuer_name=s0.subject, signer=k1)
    case("ok: a self-issued certificate is not counted in the path length", cat, "ok", [r], [leaf(s1), s1, s0])
    # extended key usage
    r = root()
    i = inter(r)
    cat = "usage"
    case("reject: the leaf is for clients only", cat, "is not for servers", [r], [leaf(i, eku=(EKU.CLIENT_AUTH,)), i])
    case("ok: the leaf is for clients and servers", cat, "ok", [r], [leaf(i, eku=(EKU.CLIENT_AUTH, EKU.SERVER_AUTH)), i])
    case("ok: the leaf is for any purpose", cat, "ok", [r], [leaf(i, eku=(x509.ObjectIdentifier("2.5.29.37.0"),)), i])
    case("ok: the leaf has no extended key usage", cat, "ok", [r], [leaf(i, eku=None), i])
    case("reject: the leaf is for code signing", cat, "is not for servers", [r], [leaf(i, eku=(EKU.CODE_SIGNING,)), i])
    ic = make("Client Inter", r, exts=ca_exts(extra=[(x509.ExtendedKeyUsage([EKU.CLIENT_AUTH]), False)]))
    case("reject: the intermediate is for clients only", cat, "the certificate of Client Inter is not for servers", [r], [leaf(ic), ic])
    isv = make("Server Inter", r, exts=ca_exts(extra=[(x509.ExtendedKeyUsage([EKU.SERVER_AUTH, EKU.CLIENT_AUTH]), False)]))
    case("ok: the intermediate is for servers", cat, "ok", [r], [leaf(isv), isv])
    ia = make("Any Inter", r, exts=ca_exts(extra=[(x509.ExtendedKeyUsage([x509.ObjectIdentifier("2.5.29.37.0")]), False)]))
    case("ok: the intermediate is for any purpose", cat, "ok", [r], [leaf(ia), ia])
    # a root that says what it is for is held to it (as OpenSSL and Go do; RFC 5280 leaves the extensions of a trust anchor to the verifier)
    rcl = root("Client Root", extra=[(x509.ExtendedKeyUsage([EKU.CLIENT_AUTH]), False)])
    rci = inter(rcl)
    case("reject: the root is for clients only", cat, "the root Client Root is not for servers", [rcl], [leaf(rcl)])
    case("reject: the root over an intermediate is for clients only", cat, "the root Client Root is not for servers", [rcl], [leaf(rci), rci])
    rsv = root("Server Root", extra=[(x509.ExtendedKeyUsage([EKU.CLIENT_AUTH, EKU.SERVER_AUTH]), False)])
    case("ok: the root is for servers", cat, "ok", [rsv], [leaf(rsv)])
    ran = root("Any Root", extra=[(x509.ExtendedKeyUsage([x509.ObjectIdentifier("2.5.29.37.0")]), False)])
    case("ok: the root is for any purpose", cat, "ok", [ran], [leaf(ran)])
    case("reject: the leaf may not sign (key encipherment only)", cat, "does not allow signing", [r], [leaf(i, key_usage=ku(sign=False, enc=True)), i])
    case("ok: the leaf may sign and encipher", cat, "ok", [r], [leaf(i, key_usage=ku(sign=True, enc=True)), i])
    case("ok: the leaf has no key usage", cat, "ok", [r], [leaf(i, key_usage=False), i])
    case("reject: the leaf may only sign certificates", cat, "does not allow signing", [r], [leaf(i, key_usage=ku(sign=False, cert_sign=True)), i])
    # extensions
    cat = "extension"
    unk = raw_ext("1.3.6.1.4.1.99999.9", der(5, b""), True)
    nunk = raw_ext("1.3.6.1.4.1.99999.9", der(5, b""), False)
    case("reject: an unknown critical extension in the leaf", cat, "an unknown critical extension", [r], [leaf(i, extra=[unk]), i])
    iu = make("Unk Inter", r, exts=ca_exts(extra=[unk]))
    case("reject: an unknown critical extension in the intermediate", cat, "an unknown critical extension", [r], [leaf(iu), iu])
    case("ok: an unknown extension that is not critical", cat, "ok", [r], [leaf(i, extra=[nunk]), i])
    case("reject: the same extension twice", cat, "twice", [r], [dup_ext_leaf(i), i])
    case("reject: a malformed extended key usage", cat, "malformed certificate (extKeyUsage)", [r], [leaf(i, eku=None, extra=[raw_ext("2.5.29.37", der(4, b"\x01"), False)]), i])
    case("reject: a malformed subject alternative name", cat, "malformed certificate (subjectAltName)", [r], [leaf(i, sans=[], extra=[raw_ext("2.5.29.17", der(48, b"\x82\x05ab"), False)]), i])
    case("reject: a malformed key usage", cat, "malformed certificate (keyUsage)", [r], [leaf(i, key_usage=False, extra=[raw_ext("2.5.29.15", der(4, b"\x01"), True)]), i])


def tlv(b, p):
    """(tag, header length, content length) of the DER element at `p`."""
    tag = b[p]
    if b[p + 1] < 128:
        return tag, 2, b[p + 1]
    lb = b[p + 1] & 0x7F
    return tag, 2 + lb, int.from_bytes(b[p + 2 : p + 2 + lb], "big")


def elements(b):
    """The elements of the DER content `b`: (tag, whole element, content)."""
    out, p = [], 0
    while p < len(b):
        tag, hl, n = tlv(b, p)
        out.append((tag, b[p : p + hl + n], b[p + hl : p + hl + n]))
        p += hl + n
    return out


def dup_ext_leaf(issuer):
    """A leaf whose certificate holds the subjectAltName extension twice (the library does not make one: the DER is edited and signed again)."""
    base = leaf(issuer)
    tbs = elements(elements(base.der)[0][2])[0][2]
    parts = elements(tbs)
    # the extensions are the [3] element, one SEQUENCE OF Extension
    k = [n for n, (t, _, _) in enumerate(parts) if t == 0xA3][0]
    exts = elements(parts[k][2])[0][2]
    san = [e for _, e, c in elements(exts) if elements(c)[0][2] == bytes.fromhex("551d11")][0]
    parts[k] = (0xA3, der(0xA3, der(0x30, exts + san)), b"")
    new_tbs = der(0x30, b"".join(e for _, e, _ in parts))
    sig = issuer.key.sign(new_tbs, ec.ECDSA(hashes.SHA256()))
    return der(0x30, new_tbs + der(0x30, _oid("1.2.840.10045.4.3.2")) + der(3, b"\x00" + sig))


def empty_subject_leaf(issuer, critical_san):
    """A leaf with an empty subject: its only name is the subjectAltName, which RFC 5280 4.1.2.6 wants critical."""
    e = [(x509.BasicConstraints(ca=False, path_length=None), True), (ku(), True), (x509.ExtendedKeyUsage([EKU.SERVER_AUTH]), False), (x509.SubjectAlternativeName(dns(HOST)), critical_san)]
    return make(x509.Name([]), issuer, exts=e)


def resign(c, issuer, edit, outer_hash=hashes.SHA256(), outer_oid="1.2.840.10045.4.3.2"):
    """`c` with the parts of its TBSCertificate changed by `edit(parts)` (a list of (tag, whole element, content)), signed again by `issuer` with ECDSA and
    `outer_hash`, the signature algorithm outside it named `outer_oid` (the one inside is left as it is): the library does not make such certificates."""
    tbs = elements(elements(c.der)[0][2])[0][2]
    parts = elements(tbs)
    edit(parts)
    new_tbs = der(0x30, b"".join(e for _, e, _ in parts))
    sig = issuer.key.sign(new_tbs, ec.ECDSA(outer_hash))
    out = der(0x30, new_tbs + der(0x30, _oid(outer_oid)) + der(3, b"\x00" + sig))
    return Raw(out, c.key, c.subject)


class Raw(C):
    """A certificate as DER that the library may refuse to load (a version 2 one with extensions)."""

    def __init__(self, der_, key, subject):
        self.cert = None
        self.key = key
        self.der = der_
        self.subject = subject


def limbo():
    """Cases made after the run of x509-limbo (9.439): each is a rule that the corpus showed to be missing or loose."""
    cat = "limbo"
    D = x509.DNSName
    r = root()
    i = inter(r)
    # the common name is no name of the host (RFC 9525 6.1)
    case("reject: a leaf with no alternative names is not for the host in its common name", cat, "is not for", [r], [leaf(i, sans=[], cn=HOST), i])
    rc = root(extra=[nc([D("example.test")], None, True)])
    ic = inter(rc)
    case("reject: a leaf with no alternative names, the host in its common name, under a permitting constraint", cat, "is not for", [rc], [leaf(ic, sans=[], cn=HOST), ic])
    # name constraints belong to CA certificates
    case("reject: a leaf with a critical name constraints extension", cat, "only a certificate authority may have", [r], [leaf(i, extra=[nc([D("example.test")], None, True)]), i])
    case("reject: a leaf with a name constraints extension that is not critical", cat, "only a certificate authority may have", [r], [leaf(i, extra=[nc(None, [D("evil.test")], False)]), i])
    # a dNSName is a host name
    for nm, bad in [("a leading dot", ".example.test"), ("an empty label", "a..example.test"), ("a trailing dot", "host.example.test."), ("an underscore", "my_host.example.test"),
                    ("a label that starts with a hyphen", "-a.example.test"), ("a label that ends with a hyphen", "a-.example.test"), ("a space", "a b.example.test"), ("a label of 64 characters", "a" * 64 + ".example.test")]:
        case("reject: an alternative name with %s" % nm, cat, "not a host name", [r], [leaf(i, sans=dns(HOST, bad)), i])
    case("ok: a punycode name and a wildcard are host names", cat, "ok", [r], [leaf(i, sans=dns("xn--bcher-kva.example.test", "*.example.test", HOST)), i])
    # an extended key usage lists at least one purpose
    case("reject: an empty extended key usage is not 'any purpose'", cat, "malformed certificate (extKeyUsage)", [r], [leaf(i, eku=None, extra=[raw_ext("2.5.29.37", der(48, b""), False)]), i])
    # keyCertSign is for CAs
    cs = x509.KeyUsage(True, False, False, False, False, True, False, False, False)
    case("reject: a leaf that is not a CA with keyCertSign", cat, "it is not a certificate authority", [r], [leaf(i, key_usage=cs), i])
    # no subject: the alternative name is critical
    case("ok: a leaf with no subject and a critical alternative name", cat, "ok", [r], [empty_subject_leaf(i, True), i])
    case("reject: a leaf with no subject and an alternative name that is not critical", cat, "its subjectAltName is not critical", [r], [empty_subject_leaf(i, False), i])
    # a CA has a name
    en = make(x509.Name([]), r, exts=ca_exts())
    case("reject: an intermediate with an empty subject", cat, "has no name", [r], [leaf(en), en])
    er = make(x509.Name([]), None, exts=ca_exts())
    case("reject: a root with an empty subject", cat, "has no name", [er], [leaf(er)])
    # a root: its dates, and what it may do
    k = ec_key()
    old = make("Twin Root", None, key=k, exts=ca_exts(), na=datetime.datetime(2026, 1, 1))
    new = make("Twin Root", None, key=k, exts=ca_exts())
    ti = make("Twin Inter", new, exts=ca_exts())
    case("reject: the root is expired", cat, "is not valid now", [old], [leaf(ti), ti])
    case("ok: an expired root and the same root renewed, both trusted (the search goes on)", cat, "ok", [old, new], [leaf(ti), ti])
    young = make("Young Root", None, exts=ca_exts(), nb=datetime.datetime(2031, 1, 1))
    case("reject: the root is not valid yet", cat, "is not valid now", [young], [leaf(young)])
    simple_root = lambda nm, expect, rt: case(nm, cat, expect, [rt], [leaf(rt)])
    simple_root("reject: a root whose key usage lacks keyCertSign", "is not allowed to sign certificates", make("Root No Sign", None, exts=ca_exts(key_usage=ku(sign=True))))
    simple_root("reject: a root that is not a CA", "is not allowed to sign certificates", make("Root Not CA", None, exts=ca_exts(ca=False, key_usage=False)))
    simple_root("reject: a root with keyCertSign and no basic constraints", "is not allowed to sign certificates", make("Root No BC", None, exts=ca_exts(ca=None)))
    simple_root("ok: an old root with no basic constraints and no key usage", "ok", make("Old Root", None, exts=ca_exts(ca=None, key_usage=False)))
    simple_root("ok: a root whose basic constraints are not critical", "ok", make("Root Soft BC", None, exts=[(x509.BasicConstraints(ca=True, path_length=None), False), (ku_ca(), True)]))
    # weak keys
    weak = rsa.generate_private_key(65537, 1024)
    wi = make("Weak Inter", r, key=weak, exts=ca_exts())
    case("reject: an RSA key of 1024 bits in an intermediate", cat, "weak RSA key", [r], [leaf(wi), wi])
    case("reject: an RSA key of 1024 bits in the leaf", cat, "weak RSA key", [r], [leaf(i, key=rsa.generate_private_key(65537, 1024)), i])
    wr = make("Weak Root", None, key=weak, exts=ca_exts())
    case("reject: an RSA key of 1024 bits in the root", cat, "weak RSA key", [wr], [leaf(wr)])
    # the version and the signature algorithms of a certificate
    base = leaf(i)

    def v2(parts):
        k_ = [n for n, (t, _, _) in enumerate(parts) if t == 0xA0][0]
        parts[k_] = (0xA0, der(0xA0, der(2, b"\x01")), b"")

    case("reject: extensions in a version 2 certificate", cat, "not version 3", [r], [resign(base, i, v2), i])
    case("reject: the signature algorithm outside is not the one inside (signed under the outside one)", cat, "the two signature algorithms differ", [r], [resign(base, i, lambda parts: None, hashes.SHA384(), "1.2.840.10045.4.3.3"), i])
    case("ok: the same certificate made again with the two algorithms alike", cat, "ok", [r], [resign(base, i, lambda parts: None), i])


def names():
    cat = "names"

    def nc_case(nm, expect, constraint, sans, host=None, crit=True, subject_cn=None, leaf_subject=None, inter_subject=None, extra_leaf=()):
        host = host or (sans[0].value if sans and hasattr(sans[0], "value") and isinstance(sans[0], x509.DNSName) else HOST)
        r = root()
        ic = make(inter_subject or "NC Inter", r, exts=ca_exts(extra=[constraint]))
        lf = leaf(ic, sans=sans, cn=subject_cn or host if isinstance(host, str) else HOST, subject=leaf_subject, extra=extra_leaf)
        case(nm, cat, expect, [r], [lf, ic], host)

    def ncx(permitted=None, excluded=None, crit=True):
        return nc(permitted, excluded, crit)

    D = x509.DNSName
    # DNS: the name and the names below it
    p = ncx(permitted=[D("example.test")])
    for nm, h, exp in [
        ("the name itself", "example.test", "ok"),
        ("a name below it", "a.example.test", "ok"),
        ("a name two labels below it", "a.b.example.test", "ok"),
        ("a name in capitals", "A.EXAMPLE.test", "ok"),
        ("a name next to it (notexample.test)", "notexample.test", "permits"),
        ("a name of another domain", "a.other.test", "permits"),
        ("a name that has it as a middle part", "example.test.other.test", "permits"),
    ]:
        nc_case("%s: permitted example.test, %s" % ("ok" if exp == "ok" else "reject", nm), exp, p, [D(h)], host=h)
    p = ncx(permitted=[D(".example.test")])
    # RFC 5280 4.2.1.10: a leading dot is for e-mail and URI constraints; a DNS constraint is a host name (9.439: x509-limbo says so, and the reading of
    # ".example.test" differs among verifiers, so it is refused, not read)
    nc_case("reject: permitted .example.test (a leading dot is not a DNS name), a name below it", "leading dot", p, [D("a.example.test")], host="a.example.test")
    nc_case("reject: permitted .example.test (a leading dot is not a DNS name), the name itself", "leading dot", p, [D("example.test")], host="example.test")
    e = ncx(excluded=[D("bad.example.test")])
    nc_case("reject: excluded bad.example.test, the name", "is excluded by", e, [D("bad.example.test")], host="bad.example.test")
    nc_case("reject: excluded bad.example.test, a name below it", "is excluded by", e, [D("x.bad.example.test")], host="x.bad.example.test")
    nc_case("ok: excluded bad.example.test, a sibling", "ok", e, [D("good.example.test")], host="good.example.test")
    nc_case("ok: excluded bad.example.test, a name that ends the same (notbad.example.test)", "ok", e, [D("notbad.example.test")], host="notbad.example.test")
    nc_case("ok: excluded bad.example.test, the parent", "ok", e, [D("example.test")], host="example.test")
    pe = ncx(permitted=[D("example.test")], excluded=[D("secret.example.test")])
    nc_case("ok: permitted example.test, excluded secret.example.test: www", "ok", pe, [D("www.example.test")], host="www.example.test")
    nc_case("reject: permitted example.test, excluded secret.example.test: secret", "is excluded by", pe, [D("a.secret.example.test")], host="a.secret.example.test")
    # wildcard names
    nc_case("ok: a wildcard leaf inside the permitted subtree", "ok", ncx(permitted=[D("example.test")]), [D("*.example.test")], host="a.example.test")
    nc_case("reject: a wildcard leaf wider than the permitted subtree", "permits", ncx(permitted=[D("sub.example.test")]), [D("*.example.test")], host="a.example.test")
    nc_case("reject: a wildcard leaf that covers an excluded name", "is excluded by", ncx(excluded=[D("bad.example.test")]), [D("*.example.test")], host="a.example.test")
    nc_case("reject: a wildcard leaf, the whole domain excluded", "is excluded by", ncx(excluded=[D("example.test")]), [D("*.example.test")], host="a.example.test")
    nc_case("ok: a wildcard leaf, another domain excluded", "ok", ncx(excluded=[D("other.test")]), [D("*.example.test")], host="a.example.test")
    nc_case("reject: a wildcard leaf, a deeper subtree excluded", "is excluded by", ncx(excluded=[D("x.y.example.test")]), [D("*.y.example.test")], host="a.y.example.test")
    # every name of the leaf, not only the one asked for
    nc_case("reject: one name inside, one outside, the inside one asked for", "permits", ncx(permitted=[D("example.test")]), [D("host.example.test"), D("evil.test")], host="host.example.test")
    nc_case("reject: one name outside first", "permits", ncx(permitted=[D("example.test")]), [D("evil.test"), D("host.example.test")], host="host.example.test")
    nc_case("reject: the excluded name is the second", "is excluded by", ncx(excluded=[D("evil.test")]), [D("host.example.test"), D("evil.test")], host="host.example.test")
    nc_case("ok: every name inside two permitted subtrees", "ok", ncx(permitted=[D("example.test"), D("other.test")]), [D("a.example.test"), D("b.other.test")], host="a.example.test")
    nc_case("ok: an empty permitted DNS name allows every name", "ok", ncx(permitted=[D("")]), [D("a.anything.test")], host="a.anything.test")
    nc_case("reject: an empty excluded DNS name excludes every name", "is excluded by", ncx(excluded=[D("")]), [D("a.anything.test")], host="a.anything.test")
    nc_case("ok: not critical but enforced as much (a name inside)", "ok", nc([D("example.test")], None, False), [D("a.example.test")], host="a.example.test")
    nc_case("reject: not critical but enforced (a name outside)", "permits", nc([D("example.test")], None, False), [D("a.evil.test")], host="a.evil.test")
    # the common name is not a name of the host (RFC 9525 6.1; 9.439: it stood for a DNS name before)
    r = root()
    ic = make("NC Inter", r, exts=ca_exts(extra=[ncx(permitted=[D("example.test")])]))
    lf = leaf(ic, sans=[x509.IPAddress(ipaddress.ip_address("192.0.2.9"))], cn="host.evil.test")
    case("reject: the common name is not taken for the host (addresses only), whatever the permitted subtree", cat, "is not for", [r], [lf, ic], "host.evil.test")
    lf = leaf(ic, sans=[], cn="host.evil.test")
    case("reject: the common name is not taken for the host (no alternative names), whatever the permitted subtree", cat, "is not for", [r], [lf, ic], "host.evil.test")
    # constraints of the root and of two levels
    r = root(extra=[ncx(permitted=[D("example.test")])])
    ic = inter(r)
    case("ok: the name constraints of the root, a name inside", cat, "ok", [r], [leaf(ic, sans=[D("a.example.test")]), ic], "a.example.test")
    case("reject: the name constraints of the root, a name outside", cat, "permits", [r], [leaf(ic, sans=[D("a.other.test")]), ic], "a.other.test")
    r = root()
    i1 = inter(r, "I1", extra=[ncx(permitted=[D("example.test")])])
    i2 = inter(i1, "I2", extra=[ncx(permitted=[D("sub.example.test")])])
    case("ok: two levels of constraints, a name inside both", cat, "ok", [r], [leaf(i2, sans=[D("a.sub.example.test")]), i2, i1], "a.sub.example.test")
    case("reject: two levels of constraints, a name inside the first only", cat, "permits", [r], [leaf(i2, sans=[D("a.example.test")]), i2, i1], "a.example.test")
    i2b = inter(i1, "I2b", extra=[ncx(permitted=[D("other.test")])])
    case("reject: the lower CA permits what the upper one does not", cat, "permits", [r], [leaf(i2b, sans=[D("a.other.test")]), i2b, i1], "a.other.test")
    i1x = inter(r, "I1x", extra=[ncx(excluded=[D("bad.test")])])
    i2x = inter(i1x, "I2x", extra=[ncx(permitted=[D("example.test")])])
    case("reject: an excluded name of the upper CA under a permitting lower CA", cat, "is excluded by", [r], [leaf(i2x, sans=[D("bad.test")]), i2x, i1x], "bad.test")
    # a CA below a constraining CA carries names too
    r = root()
    i1 = inter(r, "I1", extra=[ncx(permitted=[D("example.test")])])
    iname = make("I2", i1, exts=ca_exts(extra=[(x509.SubjectAlternativeName([D("ca.evil.test")]), False)]))
    case("reject: the names of a CA below a constraining CA are checked", cat, "permits", [r], [leaf(iname, sans=[D("a.example.test")]), iname, i1], "a.example.test")
    # a self-issued certificate in the middle is not checked, the leaf always
    k = ec_key()
    s0 = make("Roll", r, key=k, exts=ca_exts(extra=[ncx(permitted=[D("example.test")])]))
    s1 = make("Roll", None, key=ec_key(), exts=ca_exts(extra=[(x509.SubjectAlternativeName([D("evil.test")]), False)]), issuer_name=s0.subject, signer=k)
    case("ok: a self-issued certificate below the constraining CA is not checked", cat, "ok", [r], [leaf(s1, sans=[D("a.example.test")]), s1, s0], "a.example.test")
    case("reject: the leaf below a self-issued certificate is checked", cat, "permits", [r], [leaf(s1, sans=[D("a.evil.test")]), s1, s0], "a.evil.test")
    # IP addresses
    IP = lambda a: x509.IPAddress(ipaddress.ip_address(a))
    N = lambda a: x509.IPAddress(ipaddress.ip_network(a))
    nc_case("ok: permitted 192.0.2.0/24, an address inside", "ok", ncx(permitted=[N("192.0.2.0/24")]), [IP("192.0.2.5")], host="192.0.2.5")
    nc_case("reject: permitted 192.0.2.0/24, an address outside", "permits", ncx(permitted=[N("192.0.2.0/24")]), [IP("198.51.100.1")], host="198.51.100.1")
    nc_case("reject: permitted 192.0.2.0/24, the next network", "permits", ncx(permitted=[N("192.0.2.0/24")]), [IP("192.0.3.1")], host="192.0.3.1")
    nc_case("ok: permitted 192.0.2.0/24, the last address", "ok", ncx(permitted=[N("192.0.2.0/24")]), [IP("192.0.2.255")], host="192.0.2.255")
    nc_case("reject: permitted 192.0.2.0/24, an IPv6 address", "permits", ncx(permitted=[N("192.0.2.0/24")]), [IP("2001:db8::1")], host="2001:db8::1")
    nc_case("reject: excluded 192.0.2.0/24, an address inside", "is excluded by", ncx(excluded=[N("192.0.2.0/24")]), [IP("192.0.2.7")], host="192.0.2.7")
    nc_case("ok: excluded 192.0.2.0/24, an address outside", "ok", ncx(excluded=[N("192.0.2.0/24")]), [IP("192.0.3.7")], host="192.0.3.7")
    nc_case("ok: excluded 192.0.2.0/24, an IPv6 address", "ok", ncx(excluded=[N("192.0.2.0/24")]), [IP("2001:db8::7")], host="2001:db8::7")
    nc_case("reject: excluded 192.0.2.7/32, that address", "is excluded by", ncx(excluded=[N("192.0.2.7/32")]), [IP("192.0.2.7")], host="192.0.2.7")
    nc_case("ok: excluded 192.0.2.7/32, the next address", "ok", ncx(excluded=[N("192.0.2.7/32")]), [IP("192.0.2.8")], host="192.0.2.8")
    nc_case("ok: permitted 2001:db8::/32, an address inside", "ok", ncx(permitted=[N("2001:db8::/32")]), [IP("2001:db8:1::5")], host="2001:db8:1::5")
    nc_case("reject: permitted 2001:db8::/32, an address outside", "permits", ncx(permitted=[N("2001:db8::/32")]), [IP("2001:dead::5")], host="2001:dead::5")
    nc_case("reject: permitted 2001:db8::/32, an IPv4 address", "permits", ncx(permitted=[N("2001:db8::/32")]), [IP("192.0.2.5")], host="192.0.2.5")
    nc_case("reject: excluded 2001:db8::/32, an address inside", "is excluded by", ncx(excluded=[N("2001:db8::/32")]), [IP("2001:db8::9")], host="2001:db8::9")
    nc_case("reject: permitted 10.0.0.0/8 and a DNS name and an address outside", "permits", ncx(permitted=[N("10.0.0.0/8")]), [D("host.example.test"), IP("192.0.2.1")], host="host.example.test")
    nc_case("ok: only DNS names constrained, an address is free", "ok", ncx(permitted=[D("example.test")]), [D("host.example.test"), IP("192.0.2.1")], host="host.example.test")
    nc_case("ok: only an address constrained, DNS names are free", "ok", ncx(permitted=[N("192.0.2.0/24")]), [D("host.example.test"), IP("192.0.2.1")], host="host.example.test")
    nc_case("reject: permitted 192.0.2.0/25 and an address at its end", "permits", ncx(permitted=[N("192.0.2.0/25")]), [IP("192.0.2.128")], host="192.0.2.128")
    nc_case("ok: permitted 0.0.0.0/0, any IPv4 address", "ok", ncx(permitted=[N("0.0.0.0/0")]), [IP("203.0.113.9")], host="203.0.113.9")
    # e-mail
    E = x509.RFC822Name
    nc_case("ok: permitted example.test, an address at that host", "ok", ncx(permitted=[E("example.test")]), [E("user@example.test"), D(HOST)])
    nc_case("reject: permitted example.test (a host), an address at a host below it", "permits", ncx(permitted=[E("example.test")]), [E("user@sub.example.test"), D(HOST)])
    nc_case("reject: permitted example.test, an address elsewhere", "permits", ncx(permitted=[E("example.test")]), [E("user@evil.test"), D(HOST)])
    nc_case("ok: permitted .example.test, an address at a host below it", "ok", ncx(permitted=[E(".example.test")]), [E("user@sub.example.test"), D(HOST)])
    nc_case("reject: permitted .example.test, an address at the domain itself", "permits", ncx(permitted=[E(".example.test")]), [E("user@example.test"), D(HOST)])
    nc_case("ok: permitted user@example.test, that address", "ok", ncx(permitted=[E("user@example.test")]), [E("user@example.test"), D(HOST)])
    nc_case("reject: permitted user@example.test, another user", "permits", ncx(permitted=[E("user@example.test")]), [E("other@example.test"), D(HOST)])
    nc_case("reject: excluded example.test, an address at it", "is excluded by", ncx(excluded=[E("example.test")]), [E("user@example.test"), D(HOST)])
    nc_case("ok: excluded example.test, an address elsewhere", "ok", ncx(excluded=[E("example.test")]), [E("user@other.test"), D(HOST)])
    nc_case("ok: only e-mail constrained, DNS names are free", "ok", ncx(permitted=[E("example.test")]), [D("any.where.test")], host="any.where.test")
    nc_case("ok: the host of an address in capitals", "ok", ncx(permitted=[E("example.test")]), [E("user@EXAMPLE.test"), D(HOST)])
    # the e-mail address in the subject
    r = root()
    ic = make("NC Inter", r, exts=ca_exts(extra=[ncx(permitted=[E("example.test")])]))
    sj = name(HOST, (NameOID.EMAIL_ADDRESS, "user@evil.test"))
    case("reject: an e-mail address in the subject is checked as one", cat, "permits", [r], [leaf(ic, subject=sj), ic])
    sj = name(HOST, (NameOID.EMAIL_ADDRESS, "user@example.test"))
    case("ok: an e-mail address in the subject, inside", cat, "ok", [r], [leaf(ic, subject=sj), ic])
    # URI
    U = x509.UniformResourceIdentifier
    nc_case("ok: permitted URI host .example.test", "ok", ncx(permitted=[U(".example.test")]), [U("https://a.example.test/x"), D(HOST)])
    nc_case("reject: permitted URI .example.test, another host", "permits", ncx(permitted=[U(".example.test")]), [U("https://evil.test/x"), D(HOST)])
    nc_case("ok: permitted URI host a.example.test (exact)", "ok", ncx(permitted=[U("a.example.test")]), [U("https://a.example.test:8443/x?y#z"), D(HOST)])
    nc_case("reject: permitted URI host a.example.test, a host below it", "permits", ncx(permitted=[U("a.example.test")]), [U("https://b.a.example.test/"), D(HOST)])
    nc_case("reject: excluded URI host, the host in a URI with a user", "is excluded by", ncx(excluded=[U("bad.test")]), [U("https://user@bad.test/"), D(HOST)])
    nc_case("reject: a URI with an address for a host cannot be checked", "cannot check", ncx(permitted=[U(".example.test")]), [U("https://192.0.2.1/"), D(HOST)])
    nc_case("reject: a URI without a host cannot be checked", "cannot check", ncx(permitted=[U(".example.test")]), [U("urn:example:x"), D(HOST)])
    nc_case("ok: only URIs constrained, a DNS name is free", "ok", ncx(permitted=[U(".example.test")]), [D("any.where.test")], host="any.where.test")
    # directory names
    O, CN, C_ = NameOID.ORGANIZATION_NAME, NameOID.COMMON_NAME, NameOID.COUNTRY_NAME
    r = root()
    ic = make("NC Inter", r, exts=ca_exts(extra=[ncx(permitted=[dirname((O, "Acme"))])]))
    case("ok: permitted directory name O=Acme, a subject under it", cat, "ok", [r], [leaf(ic, subject=name(HOST, (O, "Acme"))), ic])
    case("ok: the same in capitals and with spaces around", cat, "ok", [r], [leaf(ic, subject=name(HOST, (O, "  ACME "))), ic])
    case("reject: permitted directory name O=Acme, another organization", cat, "permits", [r], [leaf(ic, subject=name(HOST, (O, "Evil"))), ic])
    case("reject: permitted directory name O=Acme, a subject that is not under it", cat, "permits", [r], [leaf(ic, subject=name(HOST, (C_, "US"), (O, "Acme"))), ic])
    case("ok: a leaf without a subject and a name is free of directory name constraints", cat, "ok", [r], [empty_subject_leaf(ic, True), ic])
    ic2 = make("NC Inter", r, exts=ca_exts(extra=[ncx(excluded=[dirname((O, "Evil"))])]))
    case("reject: excluded directory name O=Evil", cat, "is excluded by", [r], [leaf(ic2, subject=name(HOST, (O, "Evil"))), ic2])
    case("ok: excluded directory name O=Evil, another organization", cat, "ok", [r], [leaf(ic2, subject=name(HOST, (O, "Acme"))), ic2])
    r = root(extra=[ncx(permitted=[dirname((O, "Acme"))])])
    r2 = root(extra=[ncx(permitted=[dirname((O, "Acme"))])])
    ica2 = make(name("Acme CA", (O, "Other")), r2, exts=ca_exts())
    case("reject: the subject of a CA below a constraining root is checked", cat, "permits", [r2], [leaf(ica2, subject=name(HOST, (O, "Acme"))), ica2])
    ica3 = make(name("Acme CA", (O, "Acme")), r2, exts=ca_exts())
    case("ok: the subject of a CA inside the constraining root", cat, "ok", [r2], [leaf(ica3, subject=name(HOST, (O, "Acme"))), ica3])
    # a kind that is not checked
    other_name = x509.OtherName(ObjectIdentifier("1.3.6.1.4.1.99999.7"), der(12, b"x"))
    r = root()
    ic = make("NC Inter", r, exts=ca_exts(extra=[ncx(permitted=[other_name])]))
    case("reject: a constraint of a kind that is not checked meets a name of that kind", cat, "cannot check", [r], [leaf(ic, sans=[D(HOST), other_name]), ic])
    case("ok: the constraint of a kind that is not checked, no name of that kind", cat, "ok", [r], [leaf(ic), ic])
    # malformed name constraints
    r = root()
    base = der(130, b"example.test")
    cases = {
        "a minimum above zero": der(48, der(160, der(48, base + der(128, b"\x01")))),
        "a maximum": der(48, der(160, der(48, base + der(129, b"\x05")))),
        "no subtrees": der(48, b""),
        "an empty list of permitted subtrees": der(48, der(160, b"")),
        "the excluded subtrees first": der(48, der(161, der(48, base)) + der(160, der(48, base))),
        "an address of 5 bytes": der(48, der(160, der(48, der(135, b"\x01\x02\x03\x04\x05")))),
        "a subtree that is not a sequence": der(48, der(160, base)),
    }
    for nm, val in cases.items():
        ic = make("NC Inter", r, exts=ca_exts(extra=[raw_ext("2.5.29.30", val, True)]))
        case("reject: name constraints with %s" % nm, cat, "malformed certificate (nameConstraints", [r], [leaf(ic), ic])
    ic = make("NC Inter", r, exts=ca_exts(extra=[raw_ext("2.5.29.30", der(48, der(160, der(48, base + der(128, b"\x00")))), True)]))
    case("reject: a minimum of zero written out (DER leaves a DEFAULT out)", cat, "malformed certificate (nameConstraints", [r], [leaf(ic, sans=[D("a.example.test")]), ic], "a.example.test")


def policy():
    cat = "policy"
    r = root()
    # nothing about policies
    i = inter(r)
    case("ok: no policies anywhere", cat, "ok", [r], [leaf(i), i])
    i = inter(r, extra=[policies(P1)])
    case("ok: policies in the intermediate and none in the leaf, none required", cat, "ok", [r], [leaf(i), i])
    i = inter(r, extra=[policies(P1), pol_constraints(require=0)])
    case("ok: a policy required, the leaf has it", cat, "ok", [r], [leaf(i, extra=[policies(P1)]), i])
    case("reject: a policy required, the leaf has none", cat, "explicit policy is required", [r], [leaf(i), i])
    case("reject: a policy required, the leaf has another", cat, "explicit policy is required", [r], [leaf(i, extra=[policies(P2)]), i])
    case("ok: a policy required, the leaf has it and another", cat, "ok", [r], [leaf(i, extra=[policies(P2, P1)]), i])
    case("ok: a policy required, the leaf says anyPolicy", cat, "ok", [r], [leaf(i, extra=[policies(ANY)]), i])
    i = inter(r, extra=[policies(ANY), pol_constraints(require=0)])
    case("ok: the intermediate says anyPolicy, the leaf has a policy", cat, "ok", [r], [leaf(i, extra=[policies(P1)]), i])
    case("reject: the intermediate says anyPolicy, the leaf has none", cat, "explicit policy is required", [r], [leaf(i), i])
    # explicit policy asked for by the root, and by the leaf
    r0 = root(extra=[pol_constraints(require=0)])
    i = inter(r0, extra=[policies(P1)])
    case("ok: the root requires a policy, the chain has it", cat, "ok", [r0], [leaf(i, extra=[policies(P1)]), i])
    plain = make("Plain", r0, exts=ca_exts())
    case("reject: the root requires a policy, the intermediate has none", cat, "explicit policy is required", [r0], [leaf(plain, extra=[policies(P1)]), plain])
    i = inter(r, extra=[policies(P1)])
    case("reject: the leaf requires a policy and has none in common", cat, "explicit policy is required", [r], [leaf(i, extra=[pol_constraints(require=0), policies(P2)]), i])
    case("ok: the leaf requires a policy and has one in common", cat, "ok", [r], [leaf(i, extra=[pol_constraints(require=0), policies(P1)]), i])
    case("reject: the leaf requires a policy and has none", cat, "explicit policy is required", [r], [leaf(i, extra=[pol_constraints(require=0)]), i])
    # the requirement counts down by the certificates that are not self-issued
    r = root()
    i1 = inter(r, "I1", extra=[policies(P1), pol_constraints(require=1)])
    i2 = inter(i1, "I2", extra=[policies(P1)])
    case("reject: required after one more certificate, the leaf has none", cat, "explicit policy is required", [r], [leaf(i2), i2, i1])
    case("ok: required after one more certificate, the leaf has the policy", cat, "ok", [r], [leaf(i2, extra=[policies(P1)]), i2, i1])
    i1c = inter(r, "I1", extra=[policies(P1), pol_constraints(require=3)])
    i2c = inter(i1c, "I2", extra=[policies(P1)])
    case("ok: required after three more certificates, the leaf has none", cat, "ok", [r], [leaf(i2c), i2c, i1c])
    i1c = inter(r, "I1", extra=[policies(P1), pol_constraints(require=2)])
    i2c = inter(i1c, "I2", extra=[policies(P1)])
    case("reject: required after two more certificates, the leaf is the second and has none", cat, "explicit policy is required", [r], [leaf(i2c), i2c, i1c])
    # a policy missing in the middle ends the tree
    i1 = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0)])
    i2n = inter(i1, "I2 None")
    case("reject: a certificate in the middle without policies", cat, "explicit policy is required", [r], [leaf(i2n, extra=[policies(P1)]), i2n, i1])
    i2 = inter(i1, "I2", extra=[policies(P1, P2)])
    case("ok: the policy goes through two certificates", cat, "ok", [r], [leaf(i2, extra=[policies(P1)]), i2, i1])
    i2d = inter(i1, "I2d", extra=[policies(P2)])
    case("reject: the second certificate leaves the policy of the first", cat, "explicit policy is required", [r], [leaf(i2d, extra=[policies(P2)]), i2d, i1])
    # mappings
    i1 = inter(r, "I1", extra=[policies(P1), mappings((P1, P2)), pol_constraints(require=0)])
    case("ok: P1 is mapped to P2, the leaf has P2", cat, "ok", [r], [leaf(i1, extra=[policies(P2)]), i1])
    case("reject: P1 is mapped to P2, the leaf has P1", cat, "explicit policy is required", [r], [leaf(i1, extra=[policies(P1)]), i1])
    i1m = inter(r, "I1", extra=[policies(P1), mappings((P1, P2), (P1, P3)), pol_constraints(require=0)])
    case("ok: P1 mapped to two policies, the leaf has the second", cat, "ok", [r], [leaf(i1m, extra=[policies(P3)]), i1m])
    i1a = inter(r, "I1", extra=[policies(ANY), mappings((P1, P2)), pol_constraints(require=0)])
    case("ok: a mapping from a policy that anyPolicy stands for", cat, "ok", [r], [leaf(i1a, extra=[policies(P2)]), i1a])
    case("ok: a mapping inside a certificate of anyPolicy, the leaf has a policy that anyPolicy stands for", cat, "ok", [r], [leaf(i1a, extra=[policies(P1)]), i1a])
    i1x = inter(r, "I1", extra=[policies(P1), mappings((ANY, P2)), pol_constraints(require=0)])
    case("reject: a mapping from anyPolicy", cat, "maps anyPolicy", [r], [leaf(i1x, extra=[policies(P2)]), i1x])
    i1y = inter(r, "I1", extra=[policies(P1), mappings((P1, ANY)), pol_constraints(require=0)])
    case("reject: a mapping to anyPolicy", cat, "maps anyPolicy", [r], [leaf(i1y, extra=[policies(P2)]), i1y])
    # inhibit policy mapping
    r = root()
    i1 = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0, inhibit=0)])
    i2 = inter(i1, "I2", extra=[policies(P1), mappings((P1, P2))])
    case("reject: the mapping is inhibited above, the policy is gone", cat, "explicit policy is required", [r], [leaf(i2, extra=[policies(P2)]), i2, i1])
    i1b = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0)])
    i2b = inter(i1b, "I2", extra=[policies(P1), mappings((P1, P2))])
    case("ok: the same without the inhibition", cat, "ok", [r], [leaf(i2b, extra=[policies(P2)]), i2b, i1b])
    i1c = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0, inhibit=1)])
    i2c = inter(i1c, "I2", extra=[policies(P1), mappings((P1, P2))])
    case("ok: the inhibition counts the certificates, the mapping is in time", cat, "ok", [r], [leaf(i2c, extra=[policies(P2)]), i2c, i1c])
    i3c = inter(i2c, "I3", extra=[policies(P2), mappings((P2, P3))])
    case("reject: the inhibition counts the certificates, the second mapping is late", cat, "explicit policy is required", [r], [leaf(i3c, extra=[policies(P3)]), i3c, i2c, i1c])
    # inhibit anyPolicy
    r = root()
    i1 = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0), inhibit_any(0)])
    case("reject: anyPolicy is inhibited, the leaf says anyPolicy", cat, "explicit policy is required", [r], [leaf(i1, extra=[policies(ANY)]), i1])
    case("ok: anyPolicy is inhibited, the leaf names the policy", cat, "ok", [r], [leaf(i1, extra=[policies(P1)]), i1])
    i1n = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0)])
    case("ok: anyPolicy is not inhibited, the leaf says anyPolicy", cat, "ok", [r], [leaf(i1n, extra=[policies(ANY)]), i1n])
    i1k = inter(r, "I1", extra=[policies(P1), pol_constraints(require=0), inhibit_any(1)])
    i2k = inter(i1k, "I2", extra=[policies(P1)])
    case("reject: anyPolicy is inhibited one certificate on, the leaf says anyPolicy", cat, "explicit policy is required", [r], [leaf(i2k, extra=[policies(ANY)]), i2k, i1k])
    i2a = inter(i1k, "I2", extra=[policies(ANY)])
    case("ok: anyPolicy is allowed in the next certificate", cat, "ok", [r], [leaf(i2a, extra=[policies(P1)]), i2a, i1k])
    ir = root(extra=[inhibit_any(0)])
    ii = inter(ir, "I1", extra=[policies(P1), pol_constraints(require=0)])
    case("reject: the root inhibits anyPolicy", cat, "explicit policy is required", [ir], [leaf(ii, extra=[policies(ANY)]), ii])
    # malformed
    r = root()
    case("reject: a policy twice in the extension", cat, "malformed certificate (a policy twice", [r], dup_policy_chain(r))
    case("reject: empty policy constraints", cat, "malformed certificate (policyConstraints)", [r], bad_constraint_chain(r))


def dup_policy_chain(r):
    i = inter(r)
    lf = leaf(i, extra=[raw_ext("2.5.29.32", der(48, der(48, _oid(P1)) + der(48, _oid(P1))), False)])
    return [lf, i]


def bad_constraint_chain(r):
    i = inter(r, extra=[raw_ext("2.5.29.36", der(48, b""), True)])
    return [leaf(i), i]


# ---------------------------------------------------------------- output
TEMPLATE = r'''// The corpus of certificate paths of 9.275. GENERATED by `tls_certpath_gen.py` (Python's `cryptography`; read there what each category holds);
// `compiler/tests/cli.rs` appends this file to a copy of `std/tls.sq` (so that `verify_chain` and the rest are in reach), builds a program that
// prints `tls.cp_main()` against that copy and runs it natively: the interpreter needs a second for every case. A case is
// `name|category|expected|host|now|roots|chain`, the certificates in base64 (DER), the expected result `ok` or text that the error holds.
// Dates are fixed, so the corpus does not age.
fn cp_cases()->List[Str]{
[
%(rows)s
]
}
// Runs the cases of `cat` through `verify_chain`: how many there are, and the lines of those whose answer is not the expected one.
fn cp_run(cat:Str)->(Int,List[Str]){
var wrong:List[Str]=[]
var count=0
for row in tls.cp_cases(){
let f=row.split("|")
if f[1]!=cat{
continue
}
count+=1
var roots:List[Bytes]=[]
for t in f[5].split(","){
if not t.is_empty(){
roots.push(base64.decode_bytes(t).unwrap())
}
}
var chain:List[Bytes]=[]
for t in f[6].split(","){
if not t.is_empty(){
chain.push(base64.decode_bytes(t).unwrap())
}
}
match tls.verify_chain(chain,roots,f[3],f[4]){
ok(_)=>{
if f[2]!="ok"{
wrong.push("{f[0]}: accepted, expected an error with `{f[2]}`")
}
}
err(why)=>{
if f[2]=="ok"{
wrong.push("{f[0]}: refused with `{why}`")
}else if not why.contains(f[2]){
wrong.push("{f[0]}: refused with `{why}`, expected `{f[2]}`")
}
}
}
}
(count,wrong)
}
// The report of all categories: a line `CATEGORY N cases, M wrong` each, the wrong ones under it, then `total N cases, M wrong`.
pub fn cp_main()->Str{
var out=""
var total=0
var bad=0
for cat in [%(cats)s]{
let(n,wrong)=tls.cp_run(cat)
total+=n
bad+=wrong.len()
out=out+"{cat} {n} cases, {wrong.len()} wrong\n"
for w in wrong{
out=out+"  {w}\n"
}
}
out+"total {total} cases, {bad} wrong\n"
}
'''


def main():
    out = sys.argv[1]
    openssl = "--openssl" in sys.argv
    for f in (basic, validity, chains, algorithms, authority, names, policy, limbo):
        f()
    rows = []
    cats = {}
    only = [a[7:].split(",") for a in sys.argv if a.startswith("--only=")]
    # --keep=OLD: a case that OLD has keeps its roots and chain (so the file does not change where a rule did not), with the category and the expected
    # answer taken from here; the cases named in REDO, and the new ones, are made fresh. Without it every chain is new.
    keep = {}
    for a in sys.argv:
        if a.startswith("--keep="):
            for line in open(a[7:], encoding="utf-8"):
                line = line.strip().rstrip(",")
                if line.startswith('"') and line.endswith('"') and line.count("|") == 6:
                    f = line[1:-1].split("|")
                    keep[f[0]] = f
    for nm, cat, expect, host, now, roots, chain in CASES:
        if only and cat not in only[0]:
            continue
        assert "|" not in nm and "|" not in expect and "{" not in nm and "{" not in expect
        if nm in keep and nm not in REDO:
            f = keep[nm]
            rows.append('"%s|%s|%s|%s|%s|%s|%s"' % (nm, cat, expect, f[3], f[4], f[5], f[6]))
            cats[cat] = cats.get(cat, 0) + 1
            continue
        rows.append('"%s|%s|%s|%s|%s|%s|%s"' % (nm, cat, expect, host, now, ",".join(b64(r) for r in roots), ",".join(b64(c) for c in chain)))
        cats[cat] = cats.get(cat, 0) + 1
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(TEMPLATE % {"rows": ",\n".join(rows), "cats": ",".join('"%s"' % c for c in cats)})
    print("%d cases: %s" % (len(CASES), cats))
    if openssl:
        compare_with_openssl()


def compare_with_openssl():
    """Lists the cases in which `openssl verify` answers differently."""
    diffs = []
    with tempfile.TemporaryDirectory() as d:
        for nm, cat, expect, host, now, roots, chain in CASES:
            if not chain or not isinstance(chain[0], C):
                continue
            cafile = os.path.join(d, "ca.pem")
            with open(cafile, "wb") as fh:
                for r in roots:
                    fh.write(pem(r))
            untrusted = os.path.join(d, "un.pem")
            with open(untrusted, "wb") as fh:
                for c in chain[1:]:
                    fh.write(pem(c))
                if len(chain) == 1:
                    fh.write(pem(chain[0]))
            leafp = os.path.join(d, "leaf.pem")
            with open(leafp, "wb") as fh:
                fh.write(pem(chain[0]))
            args = ["openssl", "verify", "-attime", str(int(NOW_DT.replace(tzinfo=datetime.timezone.utc).timestamp())), "-purpose", "sslserver", "-policy_check", "-policy", ANY, "-CAfile", cafile, "-untrusted", untrusted]
            try:
                ipaddress.ip_address(host)
                args += ["-verify_ip", host]
            except ValueError:
                args += ["-verify_hostname", host]
            args.append(leafp)
            p = subprocess.run(args, capture_output=True, text=True)
            ok = p.returncode == 0
            if ok != (expect == "ok"):
                diffs.append((nm, expect, [l for l in (p.stdout + p.stderr).splitlines() if l.startswith("error") and "verification failed" not in l][:2] or (p.stdout + p.stderr).strip().splitlines()[-1:]))
    accepted = [d_ for d_ in diffs if d_[0] in ACCEPTED]
    others = [d_ for d_ in diffs if d_[0] not in ACCEPTED]
    print("openssl differs in %d accepted cases:" % len(accepted))
    for d_ in accepted:
        print("  ", d_)
    for nm in sorted(ACCEPTED - {d_[0] for d_ in accepted}):
        print("   no longer differs, take it out of ACCEPTED:", nm)
    print("openssl differs in %d other cases:" % len(others))
    for d_ in others:
        print("  ", d_)


def pem(c):
    return (b"-----BEGIN CERTIFICATE-----\n" + base64.encodebytes(c.der if isinstance(c, C) else c) + b"-----END CERTIFICATE-----\n")


if __name__ == "__main__":
    main()
