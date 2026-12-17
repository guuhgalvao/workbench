<?php
// Workbench phase 1 probe: prints a JSON report about the running PHP build.
// Usage: php probe.php <https-url> [ini-key ...]
// Compatible with PHP 7.4 to 8.5. Used by 04-validate-php.ps1.

$url = isset($argv[1]) ? $argv[1] : '';
$keys = array_slice($argv, 2);

$report = array(
    'version' => PHP_VERSION,
    'zts' => (bool) PHP_ZTS,
    'e_all' => E_ALL,
    'ini_file' => php_ini_loaded_file(),
    'extensions' => array_map('strtolower', get_loaded_extensions()),
    'zend_extensions' => array_map('strtolower', get_loaded_extensions(true)),
    'ini' => array(),
    // Values written in the loaded php.ini (parse_ini_file). The CLI SAPI forces
    // some directives (max_execution_time=0, max_input_time=-1) both in
    // ini_get() and get_cfg_var(), so only the file shows what was set.
    'file' => array(),
    'https' => array(),
);

$parsed = array();
if ($report['ini_file']) {
    $tmp = @parse_ini_file($report['ini_file']);
    if (is_array($tmp)) { $parsed = $tmp; }
}
foreach ($keys as $key) {
    $value = ini_get($key);
    $report['ini'][$key] = ($value === false) ? null : $value;
    $report['file'][$key] = array_key_exists($key, $parsed) ? (string) $parsed[$key] : null;
}

if ($url !== '') {
    if (function_exists('curl_init')) {
        $ch = curl_init($url);
        curl_setopt($ch, CURLOPT_RETURNTRANSFER, true);
        curl_setopt($ch, CURLOPT_TIMEOUT, 20);
        $body = curl_exec($ch);
        $code = curl_getinfo($ch, CURLINFO_HTTP_CODE);
        $error = curl_error($ch);
        // No curl_close(): it is a no-op since PHP 8.0 and deprecated in 8.5.
        unset($ch);
        $report['https']['curl'] = array('ok' => ($body !== false && $code == 200), 'code' => $code, 'error' => $error);
    } else {
        $report['https']['curl'] = array('ok' => false, 'code' => 0, 'error' => 'curl extension not loaded');
    }

    $context = stream_context_create(array('http' => array('timeout' => 20)));
    $body = @file_get_contents($url, false, $context);
    $last = error_get_last();
    $report['https']['stream'] = array(
        'ok' => ($body !== false && strlen($body) > 0),
        'error' => ($body === false && $last) ? $last['message'] : '',
    );
}

echo "\n@@WORKBENCH-JSON@@" . json_encode($report, JSON_UNESCAPED_SLASHES) . "\n";
