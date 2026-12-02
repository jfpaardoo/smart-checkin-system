function createMockJwt(payload, signature = 'mock') {
  const encode = (obj) => Buffer.from(JSON.stringify(obj)).toString('base64url');
  return [encode({ alg: 'HS256', typ: 'JWT' }), encode(payload), signature].join('.');
}

module.exports = { createMockJwt };
